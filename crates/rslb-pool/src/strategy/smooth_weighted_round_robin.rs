use std::sync::Mutex;

use super::{Node, NodeSelector};

/// Smooth weighted round-robin (the algorithm nginx uses).
///
/// Each backend gets traffic in proportion to its weight, and picks for a
/// heavy backend are spread out, not sent in a burst. With weights 5, 1, 1
/// the order is A A B A C A A.
///
/// Per selection:
/// 1. Add each backend's weight to its current value.
/// 2. Pick the backend with the highest current value (first one on a tie).
/// 3. Subtract the total weight from the picked backend's current value.
pub struct SmoothWeightedRoundRobin {
    pub state: Mutex<SmoothWrrState>,
}

/// Both fields are initialised on the first selection, when the nodes are
/// known, and change on every selection, so they sit behind one Mutex.
pub struct SmoothWrrState {
    pub total_weight: i64,
    pub current_weights: Vec<i64>,
}

impl SmoothWeightedRoundRobin {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(SmoothWrrState {
                total_weight: 0,
                current_weights: Vec::new(),
            }),
        }
    }
}

impl NodeSelector for SmoothWeightedRoundRobin {
    fn select_node(&self, nodes: &[Node]) -> Option<usize> {
        if nodes.is_empty() {
            return None;
        }

        // A panic while holding the lock can't leave this state invalid,
        // so recover from poisoning and keep serving.
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        // Lazy initialisation on the first call, or if the node count changed.
        if state.current_weights.len() != nodes.len() {
            state.total_weight = nodes.iter().map(|node| i64::from(node.config.weight)).sum();
            state.current_weights = vec![0; nodes.len()];
        }

        // 1. Add each weight to its current value.
        for (current, node) in state.current_weights.iter_mut().zip(nodes) {
            *current += i64::from(node.config.weight);
        }

        // 2. Pick the highest current value; the first one wins a tie.
        let mut selected = 0;
        for (index, &current) in state.current_weights.iter().enumerate() {
            if current > state.current_weights[selected] {
                selected = index;
            }
        }

        // 3. Subtract the total weight from the selected backend.
        let total_weight = state.total_weight;
        state.current_weights[selected] -= total_weight;

        Some(selected)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::test_nodes;

    #[test]
    fn smooth_wrr_spreads_picks_like_nginx() {
        let swrr = SmoothWeightedRoundRobin::new();
        let nodes = test_nodes::with_weights(&[5, 1, 1]);
        let picked: Vec<_> = (0..7).map(|_| swrr.select_node(&nodes).unwrap()).collect();
        // A A B A C A A
        assert_eq!(picked, vec![0, 0, 1, 0, 2, 0, 0]);
    }

    #[test]
    fn smooth_wrr_matches_weights_over_many_rounds() {
        let swrr = SmoothWeightedRoundRobin::new();
        let nodes = test_nodes::with_weights(&[3, 2, 1]);
        let mut counts = [0; 3];
        for _ in 0..600 {
            counts[swrr.select_node(&nodes).unwrap()] += 1;
        }
        assert_eq!(counts, [300, 200, 100]);
    }

    #[test]
    fn smooth_wrr_treats_zero_weight_as_one() {
        let swrr = SmoothWeightedRoundRobin::new();
        let nodes = test_nodes::with_weights(&[0, 0]);
        let picked: Vec<_> = (0..4).map(|_| swrr.select_node(&nodes).unwrap()).collect();
        assert_eq!(picked, vec![0, 1, 0, 1]);
    }

    #[test]
    fn smooth_wrr_on_empty_selects_nothing() {
        assert!(SmoothWeightedRoundRobin::new().select_node(&[]).is_none());
    }

    #[test]
    fn smooth_wrr_reinitialises_when_node_count_changes() {
        let swrr = SmoothWeightedRoundRobin::new();
        swrr.select_node(&test_nodes::with_weights(&[1, 1]));
        let nodes = test_nodes::with_weights(&[5, 1, 1]);
        let picked: Vec<_> = (0..7).map(|_| swrr.select_node(&nodes).unwrap()).collect();
        assert_eq!(picked, vec![0, 0, 1, 0, 2, 0, 0]);
    }
}
