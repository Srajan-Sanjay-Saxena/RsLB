use std::sync::Arc;

use rustls::{
    pki_types::{CertificateDer, PrivateKeyDer},
    ServerConfig,
};

use crate::tls::error::TlsError;

/// Everything rslb loads from PEM files for one side of TLS.
///
/// - `cert_chain` and `private_key` are rslb's identity: who rslb is. The chain
///   holds rslb's certificate followed by any intermediate CA certificates. It
///   is sent during the handshake; the private key never is.
/// - `root_ca_certificates` is whom rslb trusts: the CAs used to verify the
///   other side's certificate. `Tls` doesn't verify clients, so it's empty
///   there. `Mtls` uses it to verify backends.
pub struct Credentials {
    pub cert_chain: Vec<CertificateDer<'static>>,
    pub private_key: PrivateKeyDer<'static>,
    pub root_ca_certificates: Vec<CertificateDer<'static>>,
}

impl Credentials {
    /// Build the rustls server config that terminates client TLS with
    /// `cert_chain` and `private_key`. Shared by `Tls` and `Mtls`.
    pub fn server_config(&self) -> Result<ServerConfig, TlsError> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());

        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(TlsError::InvalidServerConfig)?
            .with_no_client_auth()
            .with_single_cert(
                self.cert_chain.clone(),
                self.private_key.clone_key(),
            )
            .map_err(TlsError::InvalidServerConfig)?;

        // Advertise HTTP/1.1 through ALPN.
        config.alpn_protocols = vec![b"http/1.1".to_vec()];

        Ok(config)
    }
}
