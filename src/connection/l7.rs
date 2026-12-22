use std::{
    convert::Infallible,
    io,
    net::SocketAddr,
    sync::Arc,
};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};

use hyper::{
    body::Incoming,
    header::HOST,
    http::request::Parts,
    server::conn::http1,
    service::service_fn,
    Request,
    Response,
    StatusCode,
    Uri,
};

use hyper_rustls::HttpsConnectorBuilder;
use hyper_util::{
    client::legacy::{connect::Connect, Client},
    rt::{TokioExecutor, TokioIo},
};

use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpListener,
};
use tokio_rustls::TlsAcceptor;

use super::ActiveGuard;
use crate::{
    pool::{NodeSelector, Pool},
    transport_security::{Http, TransportSecurity},
};

/// Why forwarding a request to the backend failed.
enum ForwardError {
    /// Connecting to the backend or sending the request failed.
    RequestFailed(hyper_util::client::legacy::Error),
    /// The backend responded, but reading its body failed.
    ResponseBodyFailed(hyper::Error),
}

/// The Hyper client L7 uses to reach backends, and the URI scheme it speaks.
/// `C` is the connector: plain HTTP, or HTTPS with mutual TLS.
#[derive(Clone)]
struct Upstream<C> {
    client: Client<C, Full<Bytes>>,
    scheme: &'static str,
}

pub struct L7 {
    pub transport_security: TransportSecurity,
}

impl Default for L7 {
    fn default() -> Self {
        Self {
            transport_security: TransportSecurity::Plaintext(Http),
        }
    }
}

impl L7 {
    /// Plain HTTP frontend.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_transport_security(
        transport_security: TransportSecurity,
    ) -> Self {
        Self { transport_security }
    }

    pub async fn listen<S>(
        &self,
        address: SocketAddr,
        pool: Arc<Pool<S>>,
    ) -> io::Result<()>
    where
        S: NodeSelector + 'static,
    {
        // Client side: build the TLS acceptor once, before accepting
        // connections. Tls and MutualTls terminate client TLS the same way.
        let tls_acceptor = match self.transport_security.tls_setup() {
            Some(tls) => {
                tls.build_acceptor()?;
                Some(tls.acceptor()?)
            }
            None => None,
        };

        let listener = TcpListener::bind(address).await?;

        let scheme = if tls_acceptor.is_some() { "https" } else { "http" };
        println!("L7 Load Balancer listening on {scheme}://{address}");

        // Backend side: build the client once. The plain and mTLS clients have
        // different connector types, so each arm runs the generic accept loop
        // with its own Upstream.
        match &self.transport_security {
            TransportSecurity::Plaintext(_) | TransportSecurity::Tls(_) => {
                let upstream = Upstream {
                    client: Client::builder(TokioExecutor::new()).build_http(),
                    scheme: "http",
                };

                Self::accept_loop(listener, tls_acceptor, pool, upstream).await
            }

            TransportSecurity::MutualTls(mtls) => {
                // hyper-rustls runs tokio_rustls::TlsConnector over each new
                // TCP connection, and Hyper reuses those connections.
                // https_only: never fall back to plain HTTP to a backend.
                let connector = HttpsConnectorBuilder::new()
                    .with_tls_config(mtls.client_config()?)
                    .https_only()
                    .enable_http1()
                    .build();

                let upstream = Upstream {
                    client: Client::builder(TokioExecutor::new()).build(connector),
                    scheme: "https",
                };

                Self::accept_loop(listener, tls_acceptor, pool, upstream).await
            }
        }
    }

    /// Accept client connections forever, terminating TLS if configured.
    async fn accept_loop<S, C>(
        listener: TcpListener,
        tls_acceptor: Option<TlsAcceptor>,
        pool: Arc<Pool<S>>,
        upstream: Upstream<C>,
    ) -> io::Result<()>
    where
        S: NodeSelector + 'static,
        C: Connect + Clone + Send + Sync + 'static,
    {
        loop {
            let (client_stream, client_addr) = listener.accept().await?;

            println!("New connection from {client_addr}");

            // total_assigned is incremented per request by ActiveGuard.
            let pool = Arc::clone(&pool);
            let upstream = upstream.clone();

            if let Some(acceptor) = &tls_acceptor {
                // HTTPS mode: handshake first, then serve HTTP over TLS.
                // The acceptor was built once; cloning it is cheap.
                let acceptor = acceptor.clone();

                tokio::spawn(async move {
                    let tls_stream = match acceptor
                        .accept(client_stream)
                        .await
                    {
                        Ok(stream) => stream,

                        Err(error) => {
                            eprintln!(
                                "TLS handshake failed ({client_addr}): {error}"
                            );
                            return;
                        }
                    };

                    Self::serve_http_connection(
                        tls_stream,
                        pool,
                        upstream,
                    )
                    .await;
                });
            } else {
                // Plain HTTP mode.
                tokio::spawn(async move {
                    Self::serve_http_connection(
                        client_stream,
                        pool,
                        upstream,
                    )
                    .await;
                });
            }
        }
    }

    /// Serve HTTP/1 on any byte stream: a plain TcpStream or a TlsStream.
    async fn serve_http_connection<I, S, C>(
        stream: I,
        pool: Arc<Pool<S>>,
        upstream: Upstream<C>,
    )
    where
        I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
        S: NodeSelector + 'static,
        C: Connect + Clone + Send + Sync + 'static,
    {
        let io = TokioIo::new(stream);

        let service = service_fn(
            move |request: Request<Incoming>| {
                let pool = Arc::clone(&pool);
                let upstream = upstream.clone();

                async move {
                    Self::handle_request(
                        request,
                        pool,
                        upstream,
                    )
                    .await
                }
            },
        );

        if let Err(error) =
            http1::Builder::new()
                .serve_connection(io, service)
                .await
        {
            eprintln!("HTTP connection error: {error}");
        }
    }

    async fn handle_request<S, C>(
        request: Request<Incoming>,
        pool: Arc<Pool<S>>,
        upstream: Upstream<C>,
    ) -> Result<Response<Full<Bytes>>, Infallible>
    where
        S: NodeSelector + 'static,
        C: Connect + Clone + Send + Sync + 'static,
    {
        println!(
            "Received request: {} {}",
            request.method(),
            request.uri()
        );

        // 1. Select backend.
        let Some(node) = pool.pick_node() else {
            return Ok(Self::error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "No available backend",
            ));
        };

        let backend_address = node.config.address;

        println!("Selected backend: {backend_address}");

        // 2. Track this request.
        // in_flight is decremented automatically when this handler exits.
        let _connection_guard = ActiveGuard::new(
            &pool.total_assigned,
            &node.in_flight,
        );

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
            "{}://{backend_address}{path_and_query}",
            upstream.scheme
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

        // 6. Forward request and map failures to HTTP errors.
        match Self::forward_request(
            parts,
            request_body,
            backend_address,
            &upstream.client,
        )
        .await
        {
            Ok(response) => Ok(response),

            Err(ForwardError::RequestFailed(error)) => {
                eprintln!(
                    "Backend request failed ({backend_address}): {error}"
                );

                Ok(Self::error_response(
                    StatusCode::BAD_GATEWAY,
                    "Backend connection failed",
                ))
            }

            Err(ForwardError::ResponseBodyFailed(error)) => {
                eprintln!("Failed to read backend response: {error}");

                Ok(Self::error_response(
                    StatusCode::BAD_GATEWAY,
                    "Failed to read backend response",
                ))
            }
        }

        // _connection_guard is dropped here.
        // in_flight is decremented automatically.
    }

    /// Send the request to the backend and collect its response.
    async fn forward_request<C>(
        parts: Parts,
        request_body: Bytes,
        backend_address: SocketAddr,
        backend_client: &Client<C, Full<Bytes>>,
    ) -> Result<Response<Full<Bytes>>, ForwardError>
    where
        C: Connect + Clone + Send + Sync + 'static,
    {
        // Reconstruct request.
        let backend_request = Request::from_parts(
            parts,
            Full::new(request_body),
        );

        // Forward request.
        let backend_response = backend_client
            .request(backend_request)
            .await
            .map_err(ForwardError::RequestFailed)?;

        println!("Received response from {backend_address}");

        // Collect backend response body.
        let (response_parts, response_body) =
            backend_response.into_parts();

        let response_body = response_body
            .collect()
            .await
            .map_err(ForwardError::ResponseBodyFailed)?
            .to_bytes();

        // Reconstruct response for client.
        Ok(Response::from_parts(
            response_parts,
            Full::new(response_body),
        ))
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
