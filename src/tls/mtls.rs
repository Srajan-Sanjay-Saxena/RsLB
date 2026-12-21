/// Mutual TLS: the client must also present a certificate. Not implemented.
pub struct Mtls;

// TODO:
// 1. Store server credentials.
// 2. Store trusted client CA certificates.
// 3. Configure client certificate verification.
// 4. Implement TlsTerminator.
// 5. Build an mTLS-compatible TlsAcceptor.
