use std::{fs::File, io::BufReader, path::Path};

use rustls::pki_types::{CertificateDer, PrivateKeyDer};

use super::TlsError;

/// Reads rslb's TLS files from disk. Used by `TlsSetup::load_credentials`;
/// only the `tls` module can call it.
pub(super) struct TlsSetupHelper;

impl TlsSetupHelper {
    /// rslb's certificate followed by any intermediate CA certificates.
    pub(super) fn load_cert_chain(path: impl AsRef<Path>) -> Result<Vec<CertificateDer<'static>>, TlsError> {
        let path = path.as_ref();
        let read_error = |source| TlsError::ReadFile { path: path.display().to_string(), source };

        let mut reader = BufReader::new(File::open(path).map_err(read_error)?);

        let cert_chain = rustls_pemfile::certs(&mut reader)
            .collect::<Result<Vec<_>, _>>()
            .map_err(read_error)?;

        if cert_chain.is_empty() {
            return Err(TlsError::NoCertificates { path: path.display().to_string() });
        }

        Ok(cert_chain)
    }

    /// The CA certificates rslb trusts to sign the other side's certificate.
    pub(super) fn load_root_ca(path: impl AsRef<Path>) -> Result<Vec<CertificateDer<'static>>, TlsError> {
        let path = path.as_ref();
        let read_error = |source| TlsError::ReadFile { path: path.display().to_string(), source };

        let mut reader = BufReader::new(File::open(path).map_err(read_error)?);

        let root_cas = rustls_pemfile::certs(&mut reader)
            .collect::<Result<Vec<_>, _>>()
            .map_err(read_error)?;

        if root_cas.is_empty() {
            return Err(TlsError::NoCertificates { path: path.display().to_string() });
        }

        Ok(root_cas)
    }

    /// The first private key in a PEM file (PKCS#8, PKCS#1 or SEC1).
    pub(super) fn load_private_key(path: impl AsRef<Path>) -> Result<PrivateKeyDer<'static>, TlsError> {
        let path = path.as_ref();
        let read_error = |source| TlsError::ReadFile { path: path.display().to_string(), source };

        let mut reader = BufReader::new(File::open(path).map_err(read_error)?);

        rustls_pemfile::private_key(&mut reader)
            .map_err(read_error)?
            .ok_or_else(|| TlsError::NoPrivateKey { path: path.display().to_string() })
    }
}
