//! L7: an HTTP reverse proxy.
//!
//! | File            | Main responsibility                                  |
//! |-----------------|------------------------------------------------------|
//! | `l7.rs`         | L7 configuration and public entry point              |
//! | `upstream.rs`   | Outgoing backend client and connector construction   |
//! | `connection.rs` | Incoming TCP/TLS connections and HTTP serving        |
//! | `proxy.rs`      | HTTP request processing and backend forwarding       |

mod connection;
mod proxy;
mod upstream;

use std::{io, net::SocketAddr, sync::Arc};

use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use rslb_pool::{NodeSelector, Pool};
use rslb_tls::{Http, TransportSecurity};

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

    pub fn with_transport_security(transport_security: TransportSecurity) -> Self {
        Self { transport_security }
    }

    /// Tls and MutualTls terminate client TLS the same way ("https");
    /// Plaintext has no acceptor ("http").
    fn build_tls_acceptor(&self) -> io::Result<(Option<TlsAcceptor>, &'static str)> {
        match self.transport_security.tls_setup() {
            Some(tls) => {
                tls.build_acceptor()?;
                Ok((Some(tls.acceptor()?), "https"))
            }
            None => Ok((None, "http")),
        }
    }

    pub async fn listen<S>(&self, address: SocketAddr, pool: Arc<Pool<S>>) -> io::Result<()>
    where
        S: NodeSelector + 'static,
    {
        // Build TLS acceptor.
        let (tls_acceptor, scheme) = self.build_tls_acceptor()?;

        // Bind listener.
        let listener = TcpListener::bind(address).await?;

        println!("L7 Load Balancer listening on {scheme}://{address}");

        // Below we are setting up the client that will be used to connect our Rslb to our backend_client
        // Build the appropriate upstream, then start the accept loop. The plain
        // and mTLS upstreams have different connector types, so each arm calls
        // the generic accept loop with its own Upstream.
        match &self.transport_security {
            // Tls terminates at Rslb, so the connection to the backend is plain
            // HTTP, the same as Plaintext.
            TransportSecurity::Plaintext(_) | TransportSecurity::Tls(_) => {
                let upstream = upstream::build_plain_http_upstream();
                connection::accept_loop(listener, tls_acceptor, pool, upstream).await
            }

            TransportSecurity::MutualTls(mtls) => {
                let upstream = upstream::build_mtls_upstream(mtls)?;
                connection::accept_loop(listener, tls_acceptor, pool, upstream).await
            }
        }
    }
}
