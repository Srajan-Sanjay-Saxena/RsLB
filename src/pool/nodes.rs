use std::{net::SocketAddr, sync::atomic::AtomicUsize};

/// SocketAddr : General type for Ipv4 and Ipv6 adrress of running node
/// weight : field to pick corrent node in weighted round robin strategy defualted to 1
#[derive(Debug, Clone, Copy)]
pub struct NodeConfig {
    pub address: SocketAddr,
    pub weight: u32,
}

pub struct Node {
    pub config: NodeConfig,

    /// Connections (L4) or requests (L7) this node is handling right now , protected by RAI
    pub in_flight: AtomicUsize,
}

impl Node {
    pub fn new(mut config: NodeConfig) -> Self {
        if config.weight == 0 {
            config.weight = 1;
        }

        Self {
            config,
            in_flight: AtomicUsize::new(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_weight_defaults_to_one() {
        let node = |weight| Node::new(NodeConfig { address: "127.0.0.1:9000".parse().unwrap(), weight });
        assert_eq!(node(0).config.weight, 1);
        assert_eq!(node(4).config.weight, 4);
    }
}
