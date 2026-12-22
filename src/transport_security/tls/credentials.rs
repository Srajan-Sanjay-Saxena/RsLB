use std::sync::Arc;

use rustls::{
    pki_types::{CertificateDer, PrivateKeyDer},
    ServerConfig,
};

use super::TlsError;

/// Everything rslb loads from PEM files for one side of TLS.
/// - `cert_chain` : chain of certs (trust_chain) , like root_ca.crt --> intermediate ca.crt -->
///                 leaf.crt . This is the full chain of certs needed to complete the tls handshake between
///                 client(user's frontend) and Rslb , but root_ca.crt will not be a part of cert_chain for tls
///                 handhake between frontend and rslb becasue in web-browsers root_ca is preconfigured.
///
/// - `trusted_cas` : Might be there that our certs for the mtls are part of multiple root_ca's
///                 chain , that's why we are keeping the Vec<root_ca_certs> in order to verify the
///                 certs of backend_client even if root_ca of Rslb and backend_client are
///                 different
///
/// - `private_key` : leaf.crt signing private key , used to decrypt the data coming from
///                 frontend(web)
#[allow(clippy::doc_overindented_list_items)]
pub struct Credentials {
    pub cert_chain: Vec<CertificateDer<'static>>,
    pub private_key: PrivateKeyDer<'static>,
    pub trusted_cas: Vec<CertificateDer<'static>>,
}

impl Credentials {
    /// Build the rustls server config that terminates client TLS with
    /// `cert_chain` and `private_key`. Shared by `Https` and `Mtls`.
    pub fn server_config(&self) -> Result<ServerConfig, TlsError> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());

        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(TlsError::InvalidServerConfig)?
            // no client auth (mtls) is required between the frontend(web) and rslb tls termination
            // process
            .with_no_client_auth()
            .with_single_cert(self.cert_chain.clone(), self.private_key.clone_key())
            .map_err(TlsError::InvalidServerConfig)?;

        // Advertise HTTP/1.1 through ALPN.
        // A Tls extension that lets the client and server agree on which application protocol to use inside the TLS handshake itself — no extra round trip.
        config.alpn_protocols = vec![b"http/1.1".to_vec()];

        Ok(config)
    }
}
