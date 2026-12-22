use std::io;

use thiserror::Error;

/// Errors every TLS setup can hit: loading PEM files, building the acceptor,
/// and reading it back.
#[derive(Debug, Error)]
pub enum TlsError {
    /// A PEM file couldn't be opened or read.
    #[error("reading {path}: {source}")]
    ReadFile { path: String, source: io::Error },

    /// A certificate file contained no certificates.
    #[error("no certificates found in {path}")]
    NoCertificates { path: String },

    /// A key file contained no private key.
    #[error("no private key found in {path}")]
    NoPrivateKey { path: String },

    /// rustls rejected the server config, e.g. a key that doesn't match the
    /// certificate.
    #[error("invalid TLS server config: {0}")]
    InvalidServerConfig(#[source] rustls::Error),

    /// A thread panicked while holding the acceptor's write lock.
    #[error("TLS acceptor lock poisoned")]
    AcceptorLockPoisoned,

    /// `build_acceptor()` was called a second time.
    #[error("TLS acceptor already built")]
    AlreadyBuilt,

    /// `acceptor()` was called before `build_acceptor()`.
    #[error("TLS acceptor has not been built")]
    NotBuilt,
}

/// Errors only mutual TLS to backends can produce.
#[derive(Debug, Error)]
pub enum MtlsError {
    /// A backend CA certificate couldn't be added to the trust store.
    #[error("invalid backend CA certificate: {0}")]
    InvalidRootCertificate(#[source] rustls::Error),

    /// rustls rejected the client config, e.g. rslb's certificate and key
    /// don't match.
    #[error("invalid mTLS client config: {0}")]
    InvalidClientConfig(#[source] rustls::Error),
}

/// Lets `?` use these errors in functions that return `io::Result`, such as
/// `L7::listen`. Each variant maps to the closest `io::ErrorKind`.
impl From<TlsError> for io::Error {
    fn from(error: TlsError) -> Self {
        let kind = match &error {
            TlsError::ReadFile { source, .. } => source.kind(),
            TlsError::NoCertificates { .. } | TlsError::NoPrivateKey { .. } => io::ErrorKind::InvalidData,
            TlsError::InvalidServerConfig(_) => io::ErrorKind::InvalidInput,
            TlsError::AcceptorLockPoisoned => io::ErrorKind::Other,
            TlsError::AlreadyBuilt => io::ErrorKind::AlreadyExists,
            TlsError::NotBuilt => io::ErrorKind::NotFound,
        };

        io::Error::new(kind, error)
    }
}

impl From<MtlsError> for io::Error {
    fn from(error: MtlsError) -> Self {
        io::Error::new(io::ErrorKind::InvalidInput, error)
    }
}
