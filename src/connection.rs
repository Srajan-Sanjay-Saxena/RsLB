use std::sync::atomic::{AtomicUsize, Ordering};

pub mod l4;
pub mod l7;

pub use l4::L4;
pub use l7::L7;

use crate::tls::{Mtls, Tls};

pub enum LBMode {
    Transport(L4),
    Application(L7),
}

/// Plain HTTP frontend: no TLS configuration to build.
pub struct Http;

/// How L7 secures traffic.
///
/// - `Http`: plain HTTP from clients and to backends.
/// - `Https`: terminate TLS from clients, plain HTTP to backends.
/// - `MutualTls`: terminate TLS from clients, mutual TLS to backends
///   (`Mtls` is implemented; L7 doesn't use it yet).
pub enum ConnectionMode {
    Http(Http),
    Https(Tls),
    MutualTls(Mtls),
}

/// RAII guard for one unit of work assigned to a backend: a TCP connection
/// in L4, an HTTP request in L7.
///
/// Creating it increments the pool's cumulative `total_connections` and the
/// backend's `active_connections`. Dropping it decrements
/// `active_connections`, on every exit path: normal completion, early
/// returns, and cancellation.
struct ConnectionGuard<'a> {
    total_connections: &'a AtomicUsize,
    active_connections: &'a AtomicUsize,
}

impl<'a> ConnectionGuard<'a> {
    fn new(
        total_connections: &'a AtomicUsize,
        active_connections: &'a AtomicUsize,
    ) -> Self {
        total_connections.fetch_add(1, Ordering::Relaxed);
        active_connections.fetch_add(1, Ordering::Relaxed);

        Self {
            total_connections,
            active_connections,
        }
    }
}

impl Drop for ConnectionGuard<'_> {
    fn drop(&mut self) {
        self.active_connections.fetch_sub(1, Ordering::Relaxed);
    }
}
