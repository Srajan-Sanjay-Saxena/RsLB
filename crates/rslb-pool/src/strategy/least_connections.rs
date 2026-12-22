use std::sync::atomic::Ordering;

use super::{Node, NodeSelector};

pub struct LeastConnections;

impl NodeSelector for LeastConnections {
    fn select_node(&self, nodes: &[Node]) -> Option<usize> {
        nodes
            .iter()
            .enumerate()
            .min_by_key(|(_, node)| node.in_flight.load(Ordering::Relaxed))
            .map(|(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::test_nodes;

    #[test]
    fn least_connections_selects_the_least_loaded_node() {
        let nodes = test_nodes::with_in_flight(&[5, 2, 7]);
        assert_eq!(LeastConnections.select_node(&nodes), Some(1));
    }

    #[test]
    fn least_connections_breaks_ties_with_the_first_node() {
        let nodes = test_nodes::with_in_flight(&[3, 1, 1]);
        assert_eq!(LeastConnections.select_node(&nodes), Some(1));
    }

    #[test]
    fn least_connections_follows_changing_counts() {
        let nodes = test_nodes::with_in_flight(&[0, 1]);
        assert_eq!(LeastConnections.select_node(&nodes), Some(0));

        nodes[0].in_flight.fetch_add(2, Ordering::Relaxed);
        assert_eq!(LeastConnections.select_node(&nodes), Some(1));

        nodes[0].in_flight.fetch_sub(2, Ordering::Relaxed);
        assert_eq!(LeastConnections.select_node(&nodes), Some(0));
    }

    #[test]
    fn least_connections_on_empty_selects_nothing() {
        assert!(LeastConnections.select_node(&[]).is_none());
    }
}
