use std::io;

/// Something that can build a TLS acceptor for incoming connections.
///
/// The trait only defines the building step. How credentials are loaded and
/// how the TLS configuration is built belongs to each implementation.
pub trait TlsTerminator {
    fn build(&self) -> io::Result<()>;
}
