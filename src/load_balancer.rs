use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::AtomicUsize,
    },
};

use crate::{
    backend::Backend,
    connection::LBMode,
    strategy::NodeSelector,
};

pub struct LoadBalancer<S: NodeSelector> {
    pub total_connections: AtomicUsize,
    pub nodes: Vec<Backend>,
    pub strategy: S,
    pub mode: LBMode,
}

impl<S: NodeSelector + 'static> LoadBalancer<S> {
    pub fn new(strategy: S, mode: LBMode) -> Self {
        Self {
            total_connections: AtomicUsize::new(0),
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

    // Common backend selection operation.
    pub fn select_backend(&self) -> Option<&Backend> {
        let index = self.strategy.select_node(&self.nodes)?;

        self.nodes.get(index)
    }

    // Main entry point.
    pub async fn listen(
        self: Arc<Self>,
        address: SocketAddr,
    ) -> std::io::Result<()> {
        match &self.mode {
            LBMode::Transport(_l4) => {
                todo!("L4 listener not implemented yet");
            }

            LBMode::Application(l7) => {
                l7.listen(address, Arc::clone(&self)).await
            }
        }
    }
}
