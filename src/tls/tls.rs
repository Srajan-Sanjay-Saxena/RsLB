use std::{
    fs::File,
    io::{self, BufReader},
    sync::{Arc, RwLock},
};

use rustls::ServerConfig;
use tokio_rustls::TlsAcceptor;

use crate::tls::{
    credentials::Credentials,
    terminator::TlsTerminator,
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
    ) -> io::Result<Self> {
        // Read certificate file.
        let cert_file = File::open(cert_path)?;
        let mut cert_reader = BufReader::new(cert_file);

        let certificates =
            rustls_pemfile::certs(&mut cert_reader)
                .collect::<Result<Vec<_>, _>>()?;

        if certificates.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "No certificates found",
            ));
        }

        // Read private key file.
        let key_file = File::open(key_path)?;
        let mut key_reader = BufReader::new(key_file);

        let private_key =
            rustls_pemfile::private_key(&mut key_reader)?
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "No private key found",
                    )
                })?;

        let creds = Credentials {
            certificates,
            private_key,
        };

        Ok(Self {
            creds,
            acceptor: RwLock::new(None),
        })
    }

    /// Clone the built acceptor. The read lock is released before the
    /// caller runs the handshake. Cloning is cheap: the acceptor shares its
    /// configuration through an Arc.
    pub fn get_acceptor(&self) -> io::Result<TlsAcceptor> {
        let guard = self.acceptor.read().map_err(|_| {
            io::Error::other(
                "TLS acceptor lock poisoned",
            )
        })?;

        guard
            .as_ref()
            .cloned()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "TLS acceptor has not been built",
                )
            })
    }
}

impl TlsTerminator for Tls {
    fn build(&self) -> io::Result<()> {
        // Construct the Rustls server configuration.
        // clone_key() makes an owned copy, since PrivateKeyDer isn't Clone.
        // ServerConfig::builder() is deprecated since rustls 0.23.49, so the
        // crypto provider (aws-lc-rs, rustls's default) is passed explicitly.
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());

        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    error,
                )
            })?
            .with_no_client_auth()
            .with_single_cert(
                self.creds.certificates.clone(),
                self.creds.private_key.clone_key(),
            )
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    error,
                )
            })?;

        // Advertise HTTP/1.1 through ALPN.
        config.alpn_protocols =
            vec![b"http/1.1".to_vec()];

        // Construct the reusable acceptor.
        let acceptor = TlsAcceptor::from(
            Arc::new(config)
        );

        // Initialize it exactly once.
        let mut guard = self.acceptor.write().map_err(|_| {
            io::Error::other(
                "TLS acceptor lock poisoned",
            )
        })?;

        if guard.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "TLS acceptor already built",
            ));
        }

        *guard = Some(acceptor);

        Ok(())
    }
}
