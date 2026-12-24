//! One client connection: pick a node, connect to it (over mutual TLS in
//! MutualTls mode), and copy bytes both ways until either side closes.

use std::{net::SocketAddr, sync::Arc};

use tokio::{
    io::{copy_bidirectional, AsyncRead, AsyncWrite},
    net::TcpStream,
};

use tokio_rustls::{rustls::pki_types::ServerName, TlsConnector};

use rslb_pool::{NodeSelector, Pool};

use crate::connection::ActiveGuard;

/// Forward one client connection to a node. `client_stream` is a plain
/// `TcpStream` or a decrypted `TlsStream`; `tls_connector` is set only in
/// MutualTls mode.
pub(super) async fn proxy_connection<I, S>(
    client_stream: I,
    client_addr: SocketAddr,
    tls_connector: Option<TlsConnector>,
    pool: Arc<Pool<S>>,
) where
    I: AsyncRead + AsyncWrite + Unpin,
    S: NodeSelector + 'static,
{
    // 1. Select a backend.
    let Some(node) = pool.pick_node() else {
        eprintln!("No available backend");

        return;
    };

    let backend_address = node.config.address;

    println!("Selected backend: {backend_address}");

    // 2. Track this TCP connection.
    let _connection_guard = ActiveGuard::new(&pool.total_assigned, &node.in_flight);

    // 3. Connect to the selected backend.
    let backend_stream = match TcpStream::connect(backend_address).await {
        Ok(stream) => stream,

        Err(error) => {
            eprintln!("Failed to connect to backend {backend_address}: {error}");

            return;
        }
    };

    // 4. MutualTls: run the mTLS handshake with the node over that TCP
    //    connection. rslb presents its certificate and verifies the node's.
    //    The node is addressed by IP, so its certificate needs an IP SAN.
    match tls_connector {
        None => forward(client_stream, backend_stream, client_addr, backend_address).await,

        Some(connector) => {
            let server_name = ServerName::from(backend_address.ip());

            match connector.connect(server_name, backend_stream).await {
                Ok(tls_stream) => {
                    forward(client_stream, tls_stream, client_addr, backend_address).await
                }

                Err(error) => {
                    eprintln!("TLS handshake with backend {backend_address} failed: {error}")
                }
            }
        }
    }
}

/// Copy bytes in both directions until either side closes. Works for any mix
/// of plain TCP and TLS streams on either side.
async fn forward<C, B>(
    mut client_stream: C,
    mut backend_stream: B,
    client_addr: SocketAddr,
    backend_address: SocketAddr,
) where
    C: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    println!("Established connection: {client_addr} -> {backend_address}");

    // 5. Forward bytes in both directions.
    match copy_bidirectional(&mut client_stream, &mut backend_stream).await {
        Ok((client_to_backend, backend_to_client)) => {
            println!(
                "Connection closed: {backend_address}. \
                 Client -> Backend: {client_to_backend} bytes, \
                 Backend -> Client: {backend_to_client} bytes"
            );
        }

        Err(error) => {
            eprintln!("TCP forwarding failed for {backend_address}: {error}");
        }
    }
}
