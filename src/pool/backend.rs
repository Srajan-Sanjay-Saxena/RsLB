use std::{
    net::SocketAddr,
    sync::atomic::AtomicUsize,
};

pub struct Backend {
    pub socket_address: SocketAddr,
    pub active_connections: AtomicUsize,
    /// Relative share of traffic for weighted strategies. Must be >= 0.
    pub weight: i64,
}
