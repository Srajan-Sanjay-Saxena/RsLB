use std::{
    path::Path,
    sync::{Arc, RwLock},
};

use rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsAcceptor;

use super::{Credentials, MtlsError, TlsError, TlsSetup};

/// TLS on both sides of rslb, with one set of credentials.
///
/// - Client -> rslb: `build_acceptor()` makes the acceptor that terminates client TLS
///   with `creds.cert_chain`.
/// - rslb -> backend: `client_config()` makes the config for mutual TLS. rslb
///   presents the same `creds.cert_chain` as its client certificate and
///   verifies backends against `creds.trusted_cas`.
pub struct Mtls {
    pub creds: Credentials,
    /// None until `build_acceptor()` runs, then Some(acceptor) for the rest of the run.
    pub acceptor: RwLock<Option<TlsAcceptor>>,
}

impl Mtls {
    /// Load rslb's certificate and key, and the CA that signed the backends'
    /// certificates, from PEM files.
    pub fn new(
        cert_path: impl AsRef<Path>,
        key_path: impl AsRef<Path>,
        trusted_ca_path: impl AsRef<Path>,
    ) -> Result<Self, TlsError> {
        Ok(Self {
            creds: Self::load_credentials(cert_path, key_path, Some(trusted_ca_path.as_ref()))?,
            acceptor: RwLock::new(None),
        })
    }

    /// Build the rustls client config for mutual TLS to backends. L7 builds it
    /// once at startup and hands it to its backend client, so it isn't
    /// stored here.
    pub fn client_config(&self) -> Result<ClientConfig, MtlsError> {
        // Trust only the CA that signed backend certificates.
        let mut roots = RootCertStore::empty();
        for cert in &self.creds.trusted_cas {
            roots.add(cert.clone()).map_err(MtlsError::InvalidRootCertificate)?;
        }

        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());

        // No ALPN here: hyper-rustls sets it when http1 is enabled, and
        // panics if the config already has ALPN protocols.
        ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(MtlsError::InvalidClientConfig)?
            .with_root_certificates(roots)            // verify the backend
            .with_client_auth_cert(                   // prove we are rslb
                self.creds.cert_chain.clone(),
                self.creds.private_key.clone_key(),
            )
            .map_err(MtlsError::InvalidClientConfig)
    }
}

impl TlsSetup for Mtls {
    /// Build the acceptor that terminates client TLS.
    fn build_acceptor(&self) -> Result<(), TlsError> {
        let config = self.creds.server_config()?;

        let mut guard = self.acceptor.write().map_err(|_| TlsError::AcceptorLockPoisoned)?;

        if guard.is_some() {
            return Err(TlsError::AlreadyBuilt);
        }

        *guard = Some(TlsAcceptor::from(Arc::new(config)));

        Ok(())
    }

    /// Clone the built acceptor.
    fn acceptor(&self) -> Result<TlsAcceptor, TlsError> {
        let guard = self.acceptor.read().map_err(|_| TlsError::AcceptorLockPoisoned)?;

        guard.as_ref().cloned().ok_or(TlsError::NotBuilt)
    }
}
