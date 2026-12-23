//! Outgoing backend client and connector construction.

use bytes::Bytes;
use http_body_util::Full;
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::{
    client::legacy::{connect::HttpConnector, Client},
    rt::TokioExecutor,
};

use rslb_tls::{tls::MtlsError, Mtls};

/// Represents an upstream HTTP client configuration.
/// `C` is the connector type, e.g. `HttpConnector` for plain HTTP
/// or `HttpsConnector` for HTTPS/mTLS. The connector establishes
/// the connection to the backend server.
#[derive(Clone)]
pub(super) struct Upstream<C> {
    pub(super) client: Client<C, Full<Bytes>>,
    pub(super) scheme: &'static str,
}

/// Plain HTTP to backends (Plaintext and Tls modes).
pub(super) fn build_plain_http_upstream() -> Upstream<HttpConnector> {
    // We might get confused why Tls and PlainText are getting handled at once . The
    // point is that in Tls mode , Tls will terminate at Rslb and from that the
    // connection to the backend_client will be plain text
    //
    //

    // -----------------------------------------------------------------------------
    // HTTP CONNECTOR — hyper_util::client::legacy::connect::HttpConnector
    // -----------------------------------------------------------------------------
    //
    // `HttpConnector` is the default TCP connector provided by `hyper-util` for
    // establishing outgoing HTTP connections.
    //
    // Its responsibilities include:
    // - Resolving backend hostnames through DNS.
    // - Establishing TCP connections to resolved backend addresses.
    // - Configuring TCP socket-level options before connecting.
    // - Providing the underlying connection to Hyper's HTTP client.
    //
    // IMPORTANT:
    // `HttpConnector` handles TCP connectivity, not the HTTP request itself.
    // Hyper's Client uses the established connection to perform HTTP communication.
    //
    //
    //
    // EXPLICIT CONNECTOR CONSTRUCTION:
    //
    // let mut connector = HttpConnector::new();
    //
    // let client = Client::builder(TokioExecutor::new())
    //     .build(connector);
    //
    //
    //
    // AVAILABLE CONFIGURATION OPTIONS:
    //
    // 1. enforce_http(bool)
    //
    //    Controls whether destination URIs must use the `http` scheme.
    //
    //    Example:
    //    connector.enforce_http(true);
    //
    //    - true: Only HTTP destinations are accepted.
    //    - false: The connector does not enforce the HTTP scheme.
    //    - Enabled by default.
    //
    // 2. set_connect_timeout(Option<Duration>)
    //
    //    Configures the maximum time allowed for establishing a TCP connection.
    //
    //    Example:
    //    connector.set_connect_timeout(Some(Duration::from_secs(3)));
    //
    //    - Useful when a backend is unreachable or slow to accept connections.
    //    - If DNS resolves to multiple IP addresses, the timeout is divided
    //      across the connection attempts.
    //    - Default: None (no explicit connection timeout).
    //
    // 3. set_keepalive(Option<Duration>)
    //
    //    Enables TCP SO_KEEPALIVE.
    //
    //    Example:
    //    connector.set_keepalive(Some(Duration::from_secs(60)));
    //
    //    - Configures how long a connection remains idle before TCP starts
    //      sending keepalive probes.
    //    - Helps detect dead or unreachable peers.
    //    - Default: None (disabled).
    //
    // 4. set_keepalive_interval(Option<Duration>)
    //
    //    Configures the interval between successive TCP keepalive probes when
    //    the previous probe has not been acknowledged.
    //
    //    Example:
    //    connector.set_keepalive_interval(Some(Duration::from_secs(10)));
    //
    // 5. set_keepalive_retries(Option<u32>)
    //
    //    Configures how many unanswered keepalive probes TCP sends before
    //    considering the remote endpoint unavailable.
    //
    //    Example:
    //    connector.set_keepalive_retries(Some(5));
    //
    // WHY WE USE build_http() IN RsLB:
    //
    // Instead of manually constructing an HttpConnector:
    //
    // let mut connector = HttpConnector::new();
    // connector.enforce_http(true);
    //
    // let client = Client::builder(TokioExecutor::new())
    //     .build(connector);
    //
    // We use:
    //
    // let client = Client::builder(TokioExecutor::new())
    //     .build_http();
    //
    // `build_http()` is a convenience method that constructs an HttpConnector
    // internally using its default configuration.
    //
    // HTTP destinations are permitted by default, and the default connector
    // configuration is sufficient for our current plaintext upstream.
    //
    // We do not currently need custom TCP socket configuration, so using
    // build_http() keeps the implementation concise.
    //
    // If we later need custom connecly and pass it to build().
    //
    // IMPORTANT DISTINCTION:
    //
    // build_http() does not establish a TLS connection.
    //
    // For HTTPS/mTLS upstream connections, we use HttpsConnectorBuilder
    // from hyper-rustls, which integrates Rustls with Hyper's HTTP client.
    //
    // -----------------------------------------------------------------------------
    Upstream {
        client: Client::builder(TokioExecutor::new()).build_http(),
        scheme: "http",
    }
}

/// Mutual TLS to backends (MutualTls mode).
pub(super) fn build_mtls_upstream(
    mtls: &Mtls,
) -> Result<Upstream<HttpsConnector<HttpConnector>>, MtlsError> {
    // Client connection config builder for mtls and custom backend_client connection.
    let connector = HttpsConnectorBuilder::new()
        .with_tls_config(mtls.client_config()?)
        .https_only()
        .enable_http1()
        .build();

    Ok(Upstream {
        client: Client::builder(TokioExecutor::new()).build(connector),
        scheme: "https",
    })
}
