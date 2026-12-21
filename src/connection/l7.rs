use std::{
    convert::Infallible,
    io,
    net::SocketAddr,
    sync::Arc,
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
    load_balancer::LoadBalancer,
    strategy::NodeSelector,
};

pub struct L7;

impl L7 {
    pub async fn listen<S: NodeSelector + 'static>(
        &self,
        address: SocketAddr,
        lb: Arc<LoadBalancer<S>>,
    ) -> io::Result<()> {
        let listener = TcpListener::bind(address).await?;

        println!("L7 Load Balancer listening on {address}");

        loop {
            let (stream, client_addr) = listener.accept().await?;

            println!("New connection from {client_addr}");

            lb.total_connections.fetch_add(
                1,
                std::sync::atomic::Ordering::Relaxed,
            );

            // Give this connection task its own Arc handle.
            let lb = Arc::clone(&lb);

            tokio::spawn(async move {
                let io = TokioIo::new(stream);

                let connection = http1::Builder::new()
                    .serve_connection(
                        io,
                        service_fn(move |request| {
                            // Give this request handler an Arc handle.
                            let lb = Arc::clone(&lb);

                            async move {
                                Self::handle_request(request, lb).await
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
        lb: Arc<LoadBalancer<S>>,
    ) -> Result<Response<Full<Bytes>>, Infallible> {
        println!(
            "Received request: {} {}",
            request.method(),
            request.uri()
        );

        // Ask LoadBalancer to select a backend.
        let backend = lb.select_backend();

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
