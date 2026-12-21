pub mod backend;
pub mod strategy;

use std::sync::atomic::AtomicUsize;

pub use backend::{Backend, BackendConfig};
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

    /// Add backends from their configs. A weight of 0 defaults to 1.
    pub fn add_nodes(&mut self, configs: Vec<BackendConfig>) {
        self.nodes.extend(configs.into_iter().map(Backend::new));
    }

    pub fn select_backend(&self) -> Option<&Backend> {
        let index = self.strategy.select_node(&self.nodes)?;
        self.nodes.get(index)
    }
}
