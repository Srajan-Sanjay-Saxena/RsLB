use rand::RngExt;

use super::{Node, NodeSelector};

/// Picks a uniformly random backend for every selection.
pub struct Random;

impl NodeSelector for Random {
    fn select_node(&self, nodes: &[Node]) -> Option<usize> {
        if nodes.is_empty() {
            return None;
        }

        // random_range(0..len) returns an index in 0..len, always < len.
        Some(rand::rng().random_range(0..nodes.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::test_nodes;

    #[test]
    fn random_always_selects_an_index_below_the_length() {
        let nodes = test_nodes::with_weights(&[1, 1, 1]);
        for _ in 0..1_000 {
            let index = Random.select_node(&nodes).unwrap();
            assert!(index < nodes.len());
        }
    }

    #[test]
    fn random_eventually_selects_every_node() {
        let nodes = test_nodes::with_weights(&[1, 1, 1]);
        let mut seen = [false; 3];
        for _ in 0..1_000 {
            seen[Random.select_node(&nodes).unwrap()] = true;
        }
        assert_eq!(seen, [true, true, true]);
    }

    #[test]
    fn random_on_empty_selects_nothing() {
        assert!(Random.select_node(&[]).is_none());
    }
}
