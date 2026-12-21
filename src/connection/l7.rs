use std::{
    convert::Infallible,
    io,
    net::SocketAddr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};

use hyper::{
    body::Incoming,
    header::HOST,
    server::conn::http1,
    service::service_fn,
    Request,
    Response,
    StatusCode,
    Uri,
};

use hyper_util::{
    client::legacy::{connect::HttpConnector, Client},
    rt::{TokioExecutor, TokioIo},
};

use tokio::net::TcpListener;

use crate::{
    pool::Pool,
    strategy::NodeSelector,
};

struct ActiveRequestGuard<'a> {
    counter: &'a AtomicUsize,
}

impl<'a> ActiveRequestGuard<'a> {
    fn new(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);

        Self { counter }
    }
}

impl Drop for ActiveRequestGuard<'_> {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::Relaxed);
    }
}

pub struct L7;

impl L7 {
    pub async fn listen<S: NodeSelector + 'static>(
        &self,
        address: SocketAddr,
        pool: Arc<Pool<S>>,
        total_connections: Arc<AtomicUsize>,
    ) -> io::Result<()> {
        let listener = TcpListener::bind(address).await?;

        println!("L7 Load Balancer listening on {address}");

        let client: Client<HttpConnector, Full<Bytes>> =
            Client::builder(TokioExecutor::new()).build_http();

        loop {
            let (stream, client_addr) = listener.accept().await?;

            println!("New connection from {client_addr}");

            // Increment cumulative accepted TCP connections.
            total_connections.fetch_add(1, Ordering::Relaxed);

            let pool = Arc::clone(&pool);
            let client = client.clone();

            tokio::spawn(async move {
                let io = TokioIo::new(stream);

                let connection = http1::Builder::new()
                    .serve_connection(
                        io,
                        service_fn(move |request| {
                            let pool = Arc::clone(&pool);
                            let client = client.clone();

                            async move {
                                Self::handle_request(
                                    request,
                                    pool,
                                    client,
                                )
                                .await
                            }
                        }),
                    );

                if let Err(error) = connection.await {
                    eprintln!("HTTP connection error: {error}");
                }
            });
        }
    }

    async fn handle_request<S: NodeSelector + 'static>(
        request: Request<Incoming>,
        pool: Arc<Pool<S>>,
        client: Client<HttpConnector, Full<Bytes>>,
    ) -> Result<Response<Full<Bytes>>, Infallible> {
        println!(
            "Received request: {} {}",
            request.method(),
            request.uri()
        );

        // 1. Select backend.
        let Some(backend) = pool.select_backend() else {
            return Ok(Self::error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "No available backend",
            ));
        };

        let backend_address = backend.socket_address;

        println!("Selected backend: {backend_address}");

        // 2. Track active request.
        // It will automatically decrement when this handler exits.
        let _active_guard =
            ActiveRequestGuard::new(&backend.active_connections);

        // 3. Separate request metadata and body.
        let (mut parts, body) = request.into_parts();

        // 4. Collect incoming request body.
        let request_body = match body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(error) => {
                eprintln!("Failed to read client request body: {error}");

                return Ok(Self::error_response(
                    StatusCode::BAD_REQUEST,
                    "Failed to read request body",
                ));
            }
        };

        // 5. Construct backend URI.
        let path_and_query = parts
            .uri
            .path_and_query()
            .map(|value| value.as_str())
            .unwrap_or("/");

        let backend_uri: Uri = match format!(
            "http://{backend_address}{path_and_query}"
        )
        .parse()
        {
            Ok(uri) => uri,
            Err(error) => {
                eprintln!("Invalid backend URI: {error}");

                return Ok(Self::error_response(
                    StatusCode::BAD_GATEWAY,
                    "Invalid backend URI",
                ));
            }
        };

        parts.uri = backend_uri;

        // Update Host header.
        if let Ok(host) = backend_address.to_string().parse() {
            parts.headers.insert(HOST, host);
        }

        // 6. Reconstruct request.
        let backend_request = Request::from_parts(
            parts,
            Full::new(request_body),
        );

        // 7. Forward request.
        let backend_response = match client.request(backend_request).await {
            Ok(response) => response,
            Err(error) => {
                eprintln!(
                    "Backend request failed ({backend_address}): {error}"
                );

                return Ok(Self::error_response(
                    StatusCode::BAD_GATEWAY,
                    "Backend connection failed",
                ));
            }
        };

        println!("Received response from {backend_address}");

        // 8. Collect backend response body.
        let (response_parts, response_body) =
            backend_response.into_parts();

        let response_body = match response_body.collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(error) => {
                eprintln!("Failed to read backend response: {error}");

                return Ok(Self::error_response(
                    StatusCode::BAD_GATEWAY,
                    "Failed to read backend response",
                ));
            }
        };

        // 9. Reconstruct response for client.
        let response = Response::from_parts(
            response_parts,
            Full::new(response_body),
        );

        Ok(response)

        // _active_guard is dropped here.
        // active_connections is decremented automatically.
    }

    fn error_response(
        status: StatusCode,
        message: &'static str,
    ) -> Response<Full<Bytes>> {
        let mut response =
            Response::new(Full::new(Bytes::from(message)));

        *response.status_mut() = status;

        response
    }
}
