use std::path::Path;

use tokio_rustls::TlsAcceptor;

pub mod credentials;
pub mod error;
pub mod https;
pub mod mtls;
mod setup;

pub use credentials::Credentials;
pub use error::{MtlsError, TlsError};
pub use https::Https;
pub use mtls::Mtls;
use setup::TlsSetupHelper;

/// Setting up one side of TLS: load a TLS identity from PEM files, then build
/// the rustls configuration once at startup.
///
/// `Https` terminates TLS from clients. `Mtls` terminates TLS from clients and
/// also uses mutual TLS to backends. Loading credentials is the same for both,
/// so it's provided here. Each type implements `build_acceptor()` and
/// `acceptor()`.
pub trait TlsSetup {
    /// Load rslb's certificate chain and private key from PEM files, and the
    /// trusted root CAs if a path is given (`None` gives an empty list).
    fn load_credentials(
        cert_path: impl AsRef<Path>,
        key_path: impl AsRef<Path>,
        trusted_ca_path: Option<&Path>,
    ) -> Result<Credentials, TlsError>
    where
        Self: Sized,
    {
        Ok(Credentials {
            cert_chain: TlsSetupHelper::load_cert_chain(cert_path)?,
            private_key: TlsSetupHelper::load_private_key(key_path)?,
            trusted_cas: match trusted_ca_path {
                Some(path) => TlsSetupHelper::load_root_ca(path)?,
                None => Vec::new(),
            },
        })
    }

    /// Build the rustls configuration. Called once, before serving traffic.
    fn build_acceptor(&self) -> Result<(), TlsError>;

    /// Clone the built acceptor. Each type returns its own acceptor field.
    fn acceptor(&self) -> Result<TlsAcceptor, TlsError>;
}
