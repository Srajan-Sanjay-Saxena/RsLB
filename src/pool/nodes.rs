use std::{
    net::SocketAddr,
    sync::atomic::AtomicUsize,
};

/// Settings for one node (an upstream server), given when the pool is built.
#[derive(Debug, Clone, Copy)]
pub struct NodeConfig {
    pub socket_address: SocketAddr,
    /// Relative share of traffic for weighted strategies. 0 is treated as 1.
    pub weight: u32,
}

pub struct Node {
    pub config: NodeConfig,
    pub active_connections: AtomicUsize,
}

impl Node {
    /// Build a node from its config. A weight of 0 defaults to 1, so
    /// every node in the pool has a weight of at least 1.
    pub fn new(mut config: NodeConfig) -> Self {
        if config.weight == 0 {
            config.weight = 1;
        }

        Self {
            config,
            active_connections: AtomicUsize::new(0),
        }
    }
}
