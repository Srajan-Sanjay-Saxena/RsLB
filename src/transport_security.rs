//! How L7 secures traffic, on the client side and the backend side.

pub mod http;
pub mod tls;

pub use http::Http;
pub use tls::{Https, Mtls, TlsSetup};

/// How L7 secures traffic.
///
/// - `Plaintext`: plain HTTP from clients and to backends.
/// - `Tls`: terminate TLS from clients, plain HTTP to backends.
/// - `MutualTls`: terminate TLS from clients, mutual TLS to backends.
pub enum TransportSecurity {
    Plaintext(Http),
    Tls(Https),
    MutualTls(Mtls),
}

impl TransportSecurity {
    /// The setup that terminates client TLS, or None for plain HTTP.
    pub fn tls_setup(&self) -> Option<&dyn TlsSetup> {
        match self {
            Self::Plaintext(_) => None,
            Self::Tls(https) => Some(https),
            Self::MutualTls(mtls) => Some(mtls),
        }
    }
}
