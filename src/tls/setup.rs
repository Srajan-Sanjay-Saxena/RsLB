use std::{
    fs::File,
    io::BufReader,
};

use rustls::pki_types::CertificateDer;
use tokio_rustls::TlsAcceptor;

use crate::tls::{credentials::Credentials, error::TlsError};

/// Setting up one side of TLS: load a TLS identity from PEM files, then build
/// the rustls configuration once at startup.
///
/// `Tls` terminates TLS from clients. `Mtls` terminates TLS from clients and
/// also uses mutual TLS to backends. Loading credentials is the same for both,
/// so it's provided here. Each type implements `build()` and `get_acceptor()`.
pub trait TlsSetup {
    /// Load rslb's certificate chain and private key from PEM files, and the
    /// trusted root CAs if a path is given (`None` gives an empty list).
    fn load_credentials(
        cert_path: &str,
        key_path: &str,
        root_ca_path: Option<&str>,
    ) -> Result<Credentials, TlsError> {
        // Read every certificate in a PEM file. Used for the chain and the
        // root CAs. Fails if the file has none.
        let read_certificates = |path: &str| -> Result<Vec<CertificateDer<'static>>, TlsError> {
            let read_error = |source| TlsError::ReadFile { path: path.to_string(), source };

            let mut reader = BufReader::new(File::open(path).map_err(read_error)?);

            let certificates =
                rustls_pemfile::certs(&mut reader)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(read_error)?;

            if certificates.is_empty() {
                return Err(TlsError::NoCertificates { path: path.to_string() });
            }

            Ok(certificates)
        };

        let cert_chain = read_certificates(cert_path)?;

        let read_key_error = |source| TlsError::ReadFile { path: key_path.to_string(), source };

        let mut key_reader = BufReader::new(File::open(key_path).map_err(read_key_error)?);

        let private_key =
            rustls_pemfile::private_key(&mut key_reader)
                .map_err(read_key_error)?
                .ok_or_else(|| TlsError::NoPrivateKey { path: key_path.to_string() })?;

        let root_ca_certificates = match root_ca_path {
            Some(path) => read_certificates(path)?,
            None => Vec::new(),
        };

        Ok(Credentials {
            cert_chain,
            private_key,
            root_ca_certificates,
        })
    }

    /// Build the rustls configuration. Called once, before serving traffic.
    fn build(&self) -> Result<(), TlsError>;

    /// Clone the built acceptor. Each type returns its own acceptor field.
    fn get_acceptor(&self) -> Result<TlsAcceptor, TlsError>;
}
