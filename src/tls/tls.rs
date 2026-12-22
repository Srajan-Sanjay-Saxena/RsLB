use std::sync::{Arc, RwLock};

use tokio_rustls::TlsAcceptor;

use crate::tls::{
    credentials::Credentials,
    error::TlsError,
    setup::TlsSetup,
};

/// Server-side TLS: terminates HTTPS with a certificate and private key.
pub struct Tls {
    pub creds: Credentials,
    /// None until `build()` runs, then Some(acceptor) for the rest of the run.
    pub acceptor: RwLock<Option<TlsAcceptor>>,
}

impl Tls {
    /// Load the certificate chain and private key from PEM files.
    pub fn new(
        cert_path: &str,
        key_path: &str,
    ) -> Result<Self, TlsError> {
        Ok(Self {
            // Tls doesn't verify clients, so no root CAs.
            creds: Self::load_credentials(cert_path, key_path, None)?,
            acceptor: RwLock::new(None),
        })
    }
}

impl TlsSetup for Tls {
    /// Clone the built acceptor. The read lock is released before the
    /// caller runs the handshake. Cloning is cheap: the acceptor shares its
    /// configuration through an Arc.
    fn get_acceptor(&self) -> Result<TlsAcceptor, TlsError> {
        let guard = self.acceptor.read().map_err(|_| TlsError::LockPoisoned)?;

        guard.as_ref().cloned().ok_or(TlsError::NotBuilt)
    }

    fn build(&self) -> Result<(), TlsError> {
        // Construct the Rustls server configuration.
        let config = self.creds.server_config()?;

        // Construct the reusable acceptor.
        let acceptor = TlsAcceptor::from(Arc::new(config));

        // Initialize it exactly once.
        let mut guard = self.acceptor.write().map_err(|_| TlsError::LockPoisoned)?;

        if guard.is_some() {
            return Err(TlsError::AlreadyBuilt);
        }

        *guard = Some(acceptor);

        Ok(())
    }
}
