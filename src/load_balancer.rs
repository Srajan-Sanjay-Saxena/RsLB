use std::{
    io,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::AtomicUsize,
    },
};

use crate::{
    connection::LBMode,
    pool::Pool,
    strategy::NodeSelector,
};

pub struct LoadBalancer<S: NodeSelector> {
    pub pool: Arc<Pool<S>>,
    pub total_connections: Arc<AtomicUsize>,
    pub mode: LBMode,
}

impl<S: NodeSelector + 'static> LoadBalancer<S> {
    pub fn new(
        pool: Pool<S>,
        mode: LBMode,
    ) -> Self {
        Self {
            pool: Arc::new(pool),
            total_connections: Arc::new(AtomicUsize::new(0)),
            mode,
        }
    }

    pub async fn listen(
        &self,
        address: SocketAddr,
    ) -> io::Result<()> {
        match &self.mode {
            LBMode::Transport(_l4) => {
                todo!("L4 listener not implemented yet");
            }

            LBMode::Application(l7) => {
                l7.listen(
                    address,
                    Arc::clone(&self.pool),
                    Arc::clone(&self.total_connections),
                )
                .await
            }
        }
    }
}
