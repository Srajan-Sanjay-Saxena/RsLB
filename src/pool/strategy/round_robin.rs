use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Node, NodeSelector};

pub struct RoundRobin {
    pub next_index: AtomicUsize,
}

impl RoundRobin {
    pub fn new() -> Self {
        Self {
            next_index: AtomicUsize::new(0),
        }
    }
}

impl NodeSelector for RoundRobin {
    fn select_node(&self, nodes: &[Node]) -> Option<usize> {
        if nodes.is_empty() {
            return None;
        }

        let index = self.next_index.fetch_add(1, Ordering::Relaxed);

        Some(index % nodes.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::test_nodes;

    #[test]
    fn round_robin_cycles_in_order_and_wraps() {
        let rr = RoundRobin::new();
        let nodes = test_nodes::with_in_flight(&[0, 0, 0]);
        let picked: Vec<_> = (0..7).map(|_| rr.select_node(&nodes).unwrap()).collect();
        assert_eq!(picked, vec![0, 1, 2, 0, 1, 2, 0]);
    }

    #[test]
    fn round_robin_on_empty_selects_nothing() {
        let rr = RoundRobin::new();
        assert!(rr.select_node(&[]).is_none());
    }
}
