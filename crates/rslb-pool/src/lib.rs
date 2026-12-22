pub mod nodes;
pub mod strategy;

use std::sync::atomic::AtomicUsize;

pub use nodes::{Node, NodeConfig};
pub use strategy::{NodeSelector, RoundRobin};

/// nodes : vector of all nodes that are available to our Rslb
pub struct Pool<S: NodeSelector> {
    pub nodes: Vec<Node>,

    /// Round-Robin , LeastConnections , WeightedRoundRobin(Smooth distribution theorem) , Random
    pub strategy: S,

    /// Total Connections (L4) or requests (L7) assigned so far, protected using RAII.
    pub total_assigned: AtomicUsize,
}

impl<S: NodeSelector> Pool<S> {
    pub fn new(strategy: S) -> Self {
        Self {
            nodes: Vec::new(),
            strategy,
            total_assigned: AtomicUsize::new(0),
        }
    }

    /// Add backends from their configs. A weight of 0 defaults to 1.
    pub fn add_nodes(&mut self, configs: Vec<NodeConfig>) {
        // map will automatically pass the config state to the Node::new function
        self.nodes.extend(configs.into_iter().map(Node::new));
    }

    /// Picks the node based on  the strategy that we have used
    /// In this way we can encapsulate the logic of node picking inside the strategy iteself
    pub fn pick_node(&self) -> Option<&Node> {
        let index = self.strategy.select_node(&self.nodes)?;
        self.nodes.get(index)
    }
}
