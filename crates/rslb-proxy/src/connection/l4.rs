//! L4: a TCP load balancer. It never parses HTTP; it only moves bytes.
//!
//! | `TransportSecurity` | Client → rslb                  | rslb → node        |
//! |---------------------|--------------------------------|--------------------|
//! | `Plaintext`         | TCP (TLS passes through as-is) | TCP                |
//! | `Tls`               | TLS, terminated at rslb        | TCP                |
//! | `MutualTls`         | TLS, terminated at rslb        | mutual TLS         |
//!
//! | File            | Main responsibility                                  |
//! |-----------------|------------------------------------------------------|
//! | `l4.rs`         | L4 configuration and public entry point              |
//! | `connection.rs` | Incoming TCP connections and client TLS handshake    |
//! | `proxy.rs`      | Picking a node, node TLS handshake, copying bytes    |

mod connection;
mod proxy;

use std::{io, net::SocketAddr, sync::Arc};

use tokio::net::TcpListener;
use tokio_rustls::{TlsAcceptor, TlsConnector};

use rslb_pool::{NodeSelector, Pool};
use rslb_tls::{Http, TransportSecurity};

pub struct L4 {
    pub transport_security: TransportSecurity,
}

impl Default for L4 {
    fn default() -> Self {
        Self {
            transport_security: TransportSecurity::Plaintext(Http),
        }
    }
}

impl L4 {
    /// Plain TCP passthrough.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_transport_security(transport_security: TransportSecurity) -> Self {
        Self { transport_security }
    }

    /// Tls and MutualTls terminate client TLS the same way ("tls");
    /// Plaintext has no acceptor ("tcp").
    fn build_tls_acceptor(&self) -> io::Result<(Option<TlsAcceptor>, &'static str)> {
        match self.transport_security.tls_setup() {
            Some(tls) => {
                tls.build_acceptor()?;
                Ok((Some(tls.acceptor()?), "tls"))
            }
            None => Ok((None, "tcp")),
        }
    }

    /// Backend side: only MutualTls connects to nodes over TLS. L4 doesn't
    /// speak HTTP, so it uses `TlsConnector` directly; each client connection
    /// gets its own node connection, so there's nothing to pool.
    fn build_tls_connector(&self) -> io::Result<Option<TlsConnector>> {
        match &self.transport_security {
            TransportSecurity::MutualTls(mtls) => {
                Ok(Some(TlsConnector::from(Arc::new(mtls.client_config()?))))
            }
            TransportSecurity::Plaintext(_) | TransportSecurity::Tls(_) => Ok(None),
        }
    }

    pub async fn listen<S>(&self, address: SocketAddr, pool: Arc<Pool<S>>) -> io::Result<()>
    where
        S: NodeSelector + 'static,
    {
        // Build TLS acceptor (client side) and TLS connector (node side).
        let (tls_acceptor, scheme) = self.build_tls_acceptor()?;
        let tls_connector = self.build_tls_connector()?;

        // Bind listener.
        let listener = TcpListener::bind(address).await?;

        println!("L4 Load Balancer listening on {scheme}://{address}");

        // Start the accept loop.
        connection::accept_loop(listener, tls_acceptor, tls_connector, pool).await
    }
}
