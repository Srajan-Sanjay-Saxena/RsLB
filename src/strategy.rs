use std::sync::atomic::{AtomicUsize, Ordering};

use crate::backend::Backend;

pub trait NodeSelector: Send + Sync {
    fn select_node(&self, nodes: &[Backend]) -> Option<usize>;
}

pub struct RoundRobin {
    pub current_index: AtomicUsize,
}

impl RoundRobin {
    pub fn new() -> Self {
        Self {
            current_index: AtomicUsize::new(0),
        }
    }
}

impl NodeSelector for RoundRobin {
    fn select_node(&self, nodes: &[Backend]) -> Option<usize> {
        if nodes.is_empty() {
            return None;
        }

        let index = self.current_index.fetch_add(1, Ordering::Relaxed);

        Some(index % nodes.len())
    }
}

pub struct LeastConnection;

impl NodeSelector for LeastConnection {
    fn select_node(&self, nodes: &[Backend]) -> Option<usize> {
        nodes
            .iter()
            .enumerate()
            .min_by_key(|(_, backend)| {
                backend.active_connections.load(Ordering::Relaxed)
            })
            .map(|(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes_with_connections(counts: &[usize]) -> Vec<Backend> {
        counts
            .iter()
            .enumerate()
            .map(|(i, &count)| Backend {
                socket_address: format!("127.0.0.1:{}", 9000 + i).parse().unwrap(),
                active_connections: AtomicUsize::new(count),
            })
            .collect()
    }

    #[test]
    fn round_robin_cycles_in_order_and_wraps() {
        let rr = RoundRobin::new();
        let nodes = nodes_with_connections(&[0, 0, 0]);
        let picked: Vec<_> = (0..7).map(|_| rr.select_node(&nodes).unwrap()).collect();
        assert_eq!(picked, vec![0, 1, 2, 0, 1, 2, 0]);
    }

    #[test]
    fn round_robin_on_empty_selects_nothing() {
        let rr = RoundRobin::new();
        assert!(rr.select_node(&[]).is_none());
    }

    #[test]
    fn least_connection_selects_the_least_loaded_node() {
        let nodes = nodes_with_connections(&[5, 2, 7]);
        assert_eq!(LeastConnection.select_node(&nodes), Some(1));
    }

    #[test]
    fn least_connection_breaks_ties_with_the_first_node() {
        let nodes = nodes_with_connections(&[3, 1, 1]);
        assert_eq!(LeastConnection.select_node(&nodes), Some(1));
    }

    #[test]
    fn least_connection_follows_changing_counts() {
        let nodes = nodes_with_connections(&[0, 1]);
        assert_eq!(LeastConnection.select_node(&nodes), Some(0));

        nodes[0].active_connections.fetch_add(2, Ordering::Relaxed);
        assert_eq!(LeastConnection.select_node(&nodes), Some(1));

        nodes[0].active_connections.fetch_sub(2, Ordering::Relaxed);
        assert_eq!(LeastConnection.select_node(&nodes), Some(0));
    }

    #[test]
    fn least_connection_on_empty_selects_nothing() {
        assert!(LeastConnection.select_node(&[]).is_none());
    }
}
