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
use http_body_util::Full;

use hyper::{
    body::Incoming,
    server::conn::http1,
    service::service_fn,
    Request,
    Response,
    StatusCode,
};

use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use crate::{
    pool::Pool,
    strategy::NodeSelector,
};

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

        loop {
            let (stream, client_addr) = listener.accept().await?;

            println!("New connection from {client_addr}");

            total_connections.fetch_add(1, Ordering::Relaxed);

            // Give this connection task its own Arc handle.
            let pool = Arc::clone(&pool);

            tokio::spawn(async move {
                let io = TokioIo::new(stream);

                let connection = http1::Builder::new()
                    .serve_connection(
                        io,
                        service_fn(move |request| {
                            // Give this request handler an Arc handle.
                            let pool = Arc::clone(&pool);

                            async move {
                                Self::handle_request(request, pool).await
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
    ) -> Result<Response<Full<Bytes>>, Infallible> {
        println!(
            "Received request: {} {}",
            request.method(),
            request.uri()
        );

        // Ask the pool to select a backend.
        let backend = pool.select_backend();

        match backend {
            Some(backend) => {
                println!(
                    "Selected backend: {}",
                    backend.socket_address
                );

                // HTTP forwarding will be implemented here.

                Ok(Response::new(
                    Full::new(Bytes::from(
                        "Backend selected. Forwarding not implemented yet."
                    ))
                ))
            }

            None => {
                let mut response = Response::new(
                    Full::new(Bytes::from("No available backend"))
                );

                *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;

                Ok(response)
            }
        }
    }
}
