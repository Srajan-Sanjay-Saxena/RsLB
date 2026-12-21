use std::{
    net::SocketAddr,
    sync::atomic::AtomicUsize,
};

use crate::{
    backend::Backend,
    connection::LBMode,
    strategy::NodeSelector,
};

pub struct LoadBalancer<S: NodeSelector> {
    pub nodes: Vec<Backend>,
    pub strategy: S,
    pub mode: LBMode,
}

impl<S: NodeSelector> LoadBalancer<S> {
    pub fn new(strategy: S, mode: LBMode) -> Self {
        Self {
            nodes: Vec::new(),
            strategy,
            mode,
        }
    }

    pub fn add_nodes(&mut self, addresses: Vec<SocketAddr>) {
        for address in addresses {
            self.nodes.push(Backend {
                socket_address: address,
                active_connections: AtomicUsize::new(0),
            });
        }
    }

    pub fn select_backend(&mut self) -> Option<&Backend> {
        let index = self.strategy.select_node(&self.nodes)?;

        self.nodes.get(index)
    }
}
