pub mod backend;
pub mod strategy;

use std::{
    net::SocketAddr,
    sync::atomic::AtomicUsize,
};

pub use backend::Backend;
pub use strategy::{NodeSelector, RoundRobin};

pub struct Pool<S: NodeSelector> {
    pub nodes: Vec<Backend>,
    pub strategy: S,
    pub total_connections: AtomicUsize,
}

impl<S: NodeSelector> Pool<S> {
    pub fn new(strategy: S) -> Self {
        Self {
            nodes: Vec::new(),
            strategy,
            total_connections: AtomicUsize::new(0),
        }
    }

    /// Add backends that all have weight 1.
    pub fn add_nodes(&mut self, addresses: Vec<SocketAddr>) {
        self.add_weighted_nodes(
            addresses.into_iter().map(|address| (address, 1)).collect(),
        );
    }

    /// Add backends with an explicit weight each.
    pub fn add_weighted_nodes(&mut self, nodes: Vec<(SocketAddr, i64)>) {
        for (address, weight) in nodes {
            self.nodes.push(Backend {
                socket_address: address,
                active_connections: AtomicUsize::new(0),
                weight,
            });
        }
    }

    pub fn select_backend(&self) -> Option<&Backend> {
        let index = self.strategy.select_node(&self.nodes)?;
        self.nodes.get(index)
    }
}
