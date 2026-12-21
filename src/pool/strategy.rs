use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

use rand::RngExt;

use super::Backend;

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
    pub total_weights: i64,
    pub smooth_wrr_distribution: Vec<i64>,
}

impl SmoothWeightedRoundRobin {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(SmoothWrrState {
                total_weights: 0,
                smooth_wrr_distribution: Vec::new(),
            }),
        }
    }
}

impl NodeSelector for SmoothWeightedRoundRobin {
    fn select_node(&self, nodes: &[Backend]) -> Option<usize> {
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
        if state.smooth_wrr_distribution.len() != nodes.len() {
            state.total_weights = nodes
                .iter()
                .map(|node| i64::from(node.config.weight))
                .sum();
            state.smooth_wrr_distribution = vec![0; nodes.len()];
        }

        // 1. Add each weight to its current value.
        for (current, node) in state.smooth_wrr_distribution.iter_mut().zip(nodes) {
            *current += i64::from(node.config.weight);
        }

        // 2. Pick the highest current value; the first one wins a tie.
        let mut selected = 0;
        for (index, &current) in state.smooth_wrr_distribution.iter().enumerate() {
            if current > state.smooth_wrr_distribution[selected] {
                selected = index;
            }
        }

        // 3. Subtract the total weight from the selected backend.
        let total_weights = state.total_weights;
        state.smooth_wrr_distribution[selected] -= total_weights;

        Some(selected)
    }
}

/// Picks a uniformly random backend for every selection.
pub struct Random;

impl NodeSelector for Random {
    fn select_node(&self, nodes: &[Backend]) -> Option<usize> {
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
    use crate::pool::BackendConfig;

    fn nodes_with_connections(counts: &[usize]) -> Vec<Backend> {
        counts
            .iter()
            .enumerate()
            .map(|(i, &count)| {
                let backend = Backend::new(BackendConfig {
                    socket_address: format!("127.0.0.1:{}", 9000 + i).parse().unwrap(),
                    weight: 1,
                });
                backend.active_connections.store(count, Ordering::Relaxed);
                backend
            })
            .collect()
    }

    fn nodes_with_weights(weights: &[u32]) -> Vec<Backend> {
        weights
            .iter()
            .enumerate()
            .map(|(i, &weight)| {
                Backend::new(BackendConfig {
                    socket_address: format!("127.0.0.1:{}", 9000 + i).parse().unwrap(),
                    weight,
                })
            })
            .collect()
    }

    #[test]
    fn smooth_wrr_spreads_picks_like_nginx() {
        let swrr = SmoothWeightedRoundRobin::new();
        let nodes = nodes_with_weights(&[5, 1, 1]);
        let picked: Vec<_> = (0..7).map(|_| swrr.select_node(&nodes).unwrap()).collect();
        // A A B A C A A
        assert_eq!(picked, vec![0, 0, 1, 0, 2, 0, 0]);
    }

    #[test]
    fn smooth_wrr_matches_weights_over_many_rounds() {
        let swrr = SmoothWeightedRoundRobin::new();
        let nodes = nodes_with_weights(&[3, 2, 1]);
        let mut counts = [0; 3];
        for _ in 0..600 {
            counts[swrr.select_node(&nodes).unwrap()] += 1;
        }
        assert_eq!(counts, [300, 200, 100]);
    }

    #[test]
    fn zero_weight_defaults_to_one() {
        let nodes = nodes_with_weights(&[0, 4]);
        assert_eq!(nodes[0].config.weight, 1);
        assert_eq!(nodes[1].config.weight, 4);
    }

    #[test]
    fn smooth_wrr_treats_zero_weight_as_one() {
        let swrr = SmoothWeightedRoundRobin::new();
        let nodes = nodes_with_weights(&[0, 0]);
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
        swrr.select_node(&nodes_with_weights(&[1, 1]));
        let nodes = nodes_with_weights(&[5, 1, 1]);
        let picked: Vec<_> = (0..7).map(|_| swrr.select_node(&nodes).unwrap()).collect();
        assert_eq!(picked, vec![0, 0, 1, 0, 2, 0, 0]);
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

    #[test]
    fn random_always_selects_an_index_below_the_length() {
        let nodes = nodes_with_weights(&[1, 1, 1]);
        for _ in 0..1_000 {
            let index = Random.select_node(&nodes).unwrap();
            assert!(index < nodes.len());
        }
    }

    #[test]
    fn random_eventually_selects_every_node() {
        let nodes = nodes_with_weights(&[1, 1, 1]);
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
