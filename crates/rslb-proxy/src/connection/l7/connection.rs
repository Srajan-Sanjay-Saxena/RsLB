//! Incoming client connections: accept TCP, terminate TLS if configured,
//! and serve HTTP/1.

use std::{io, sync::Arc};

use hyper::{body::Incoming, server::conn::http1, service::service_fn, Request};
use hyper_util::{client::legacy::connect::Connect, rt::TokioIo};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpListener,
};
use tokio_rustls::TlsAcceptor;

use rslb_pool::{NodeSelector, Pool};

use super::{proxy, upstream::Upstream};

/// Accept client connections forever, terminating TLS if configured.
pub(super) async fn accept_loop<S, C>(
    listener: TcpListener,
    tls_acceptor: Option<TlsAcceptor>,
    pool: Arc<Pool<S>>,
    upstream: Upstream<C>,
) -> io::Result<()>
where
    S: NodeSelector + 'static,
    // Hyper Library trait bound for `Connectors`
    C: Connect + Clone + Send + Sync + 'static,
{
    loop {
        let (client_stream, client_addr) = listener.accept().await?;

        println!("New connection from {client_addr}");

        // total_assigned is incremented per request by ActiveGuard.
        let pool = Arc::clone(&pool);
        let upstream = upstream.clone();

        match &tls_acceptor {
            // HTTPS mode: handshake first, then serve HTTP over TLS.
            // The acceptor was built once; cloning it is cheap.
            Some(acceptor) => {
                let acceptor = acceptor.clone();

                tokio::spawn(async move {
                    match acceptor.accept(client_stream).await {
                        Ok(tls_stream) => {
                            serve_client_http1_connection(tls_stream, pool, upstream).await
                        }

                        Err(error) => {
                            eprintln!("TLS handshake failed ({client_addr}): {error}")
                        }
                    }
                });
            }

            // Plain HTTP mode.
            None => {
                tokio::spawn(async move {
                    serve_client_http1_connection(client_stream, pool, upstream).await;
                });
            }
        }
    }
}

/// Serve HTTP/1 on any byte stream: a plain TcpStream or a TlsStream.
async fn serve_client_http1_connection<I, S, C>(
    stream: I,
    pool: Arc<Pool<S>>,
    upstream: Upstream<C>,
) where
    I: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    S: NodeSelector + 'static,
    C: Connect + Clone + Send + Sync + 'static,
{
    let io = TokioIo::new(stream);

    let service = service_fn(move |request: Request<Incoming>| {
        let pool = Arc::clone(&pool);
        let upstream = upstream.clone();

        async move { proxy::proxy_request(request, pool, upstream).await }
    });

    if let Err(error) = http1::Builder::new().serve_connection(io, service).await {
        eprintln!("HTTP connection error: {error}");
    }
}
