//! Incoming client connections: accept TCP, and terminate TLS if configured.

use std::{io, sync::Arc};

use tokio::net::TcpListener;
use tokio_rustls::{TlsAcceptor, TlsConnector};

use rslb_pool::{NodeSelector, Pool};

use super::proxy;

/// Accept client connections forever, terminating TLS if configured.
pub(super) async fn accept_loop<S>(
    listener: TcpListener,
    tls_acceptor: Option<TlsAcceptor>,
    tls_connector: Option<TlsConnector>,
    pool: Arc<Pool<S>>,
) -> io::Result<()>
where
    S: NodeSelector + 'static,
{
    loop {
        let (client_stream, client_addr) = listener.accept().await?;

        println!("New TCP connection from {client_addr}");

        // total_assigned is incremented by ActiveGuard.
        // The connector shares its config through an Arc; cloning it is cheap.
        let pool = Arc::clone(&pool);
        let tls_connector = tls_connector.clone();

        match &tls_acceptor {
            // TLS mode: handshake first, then copy the decrypted bytes.
            // The acceptor was built once; cloning it is cheap.
            Some(acceptor) => {
                let acceptor = acceptor.clone();

                tokio::spawn(async move {
                    match acceptor.accept(client_stream).await {
                        Ok(tls_stream) => {
                            proxy::proxy_connection(tls_stream, client_addr, tls_connector, pool).await
                        }

                        Err(error) => {
                            eprintln!("TLS handshake failed ({client_addr}): {error}")
                        }
                    }
                });
            }

            // Plain TCP mode: copy the bytes as they are.
            None => {
                tokio::spawn(async move {
                    proxy::proxy_connection(client_stream, client_addr, tls_connector, pool).await;
                });
            }
        }
    }
}
