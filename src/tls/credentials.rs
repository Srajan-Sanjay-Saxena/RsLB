use rustls::pki_types::{
    CertificateDer,
    PrivateKeyDer,
};

/// The certificate chain and private key the TLS server uses.
///
/// The chain is a Vec because it can hold the server certificate followed
/// by intermediate CA certificates. The server sends the chain to the client
/// during the handshake; the private key is never sent.
pub struct Credentials {
    pub certificates: Vec<CertificateDer<'static>>,
    pub private_key: PrivateKeyDer<'static>,
}
