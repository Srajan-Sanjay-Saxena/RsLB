//! Backend selection strategies. Each strategy lives in its own file and
//! implements `NodeSelector`.

mod least_connections;
mod random;
mod round_robin;
mod smooth_weighted_round_robin;

use super::Node;

pub use least_connections::LeastConnections;
pub use random::Random;
pub use round_robin::RoundRobin;
pub use smooth_weighted_round_robin::{SmoothWeightedRoundRobin, SmoothWrrState};

/// Since NodeSelector will be passed through Pool<S> to threads that's why to make Arc: Send + Sync ,
/// in Arc<T> , T : Send + Sync.
pub trait NodeSelector: Send + Sync {
    fn select_node(&self, nodes: &[Node]) -> Option<usize>;
}

/// Test nodes shared by the strategy tests.
#[cfg(test)]
mod test_nodes {
    use std::sync::atomic::Ordering;

    use crate::pool::{Node, NodeConfig};

    /// Nodes with weight 1 and the given in-flight counts.
    pub fn with_in_flight(counts: &[usize]) -> Vec<Node> {
        counts
            .iter()
            .enumerate()
            .map(|(i, &count)| {
                let node = Node::new(NodeConfig {
                    address: format!("127.0.0.1:{}", 9000 + i).parse().unwrap(),
                    weight: 1,
                });
                node.in_flight.store(count, Ordering::Relaxed);
                node
            })
            .collect()
    }

    /// Nodes with the given weights (0 becomes 1 in `Node::new`).
    pub fn with_weights(weights: &[u32]) -> Vec<Node> {
        weights
            .iter()
            .enumerate()
            .map(|(i, &weight)| {
                Node::new(NodeConfig {
                    address: format!("127.0.0.1:{}", 9000 + i).parse().unwrap(),
                    weight,
                })
            })
            .collect()
    }
}
