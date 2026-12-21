use std::{
    net::SocketAddr,
    sync::atomic::AtomicUsize,
};

/// Settings for one backend, given when the pool is built.
#[derive(Debug, Clone, Copy)]
pub struct BackendConfig {
    pub socket_address: SocketAddr,
    /// Relative share of traffic for weighted strategies. 0 is treated as 1.
    pub weight: u32,
}

pub struct Backend {
    pub config: BackendConfig,
    pub active_connections: AtomicUsize,
}

impl Backend {
    /// Build a backend from its config. A weight of 0 defaults to 1, so
    /// every backend in the pool has a weight of at least 1.
    pub fn new(mut config: BackendConfig) -> Self {
        if config.weight == 0 {
            config.weight = 1;
        }

        Self {
            config,
            active_connections: AtomicUsize::new(0),
        }
    }
}
