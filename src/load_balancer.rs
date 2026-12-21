use std::{
    io,
    net::SocketAddr,
    sync::Arc,
};

use crate::{
    connection::LBMode,
    pool::Pool,
    strategy::NodeSelector,
};

pub struct LoadBalancer<S: NodeSelector> {
    pub pool: Arc<Pool<S>>,
    pub mode: LBMode,
}

impl<S: NodeSelector + 'static> LoadBalancer<S> {
    pub fn new(
        pool: Pool<S>,
        mode: LBMode,
    ) -> Self {
        Self {
            pool: Arc::new(pool),
            mode,
        }
    }

    pub async fn listen(
        &self,
        address: SocketAddr,
    ) -> io::Result<()> {
        match &self.mode {
            LBMode::Transport(l4) => {
                l4.listen(
                    address,
                    Arc::clone(&self.pool),
                )
                .await
            }

            LBMode::Application(l7) => {
                l7.listen(
                    address,
                    Arc::clone(&self.pool),
                )
                .await
            }
        }
    }
}
