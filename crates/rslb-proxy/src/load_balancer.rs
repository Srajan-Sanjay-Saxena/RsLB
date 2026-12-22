use std::{io, net::SocketAddr, sync::Arc};

use rslb_pool::{NodeSelector, Pool};

use crate::connection::LBMode;

/// Main struct that will be the facade for all the internalisations
/// The logic of keeping pool to be Arc is that , since for every request we are spawning a new
/// tokio thread and since tokio thread's implementation is Send + 'static , and since multiple
/// threads should have access to this pool field in order to access various methods , that's why
/// we have kept Arc.
pub struct LoadBalancer<S: NodeSelector> {
    pub pool: Arc<Pool<S>>,
    pub mode: LBMode,
}

/// The logic of doing NodeSelector + 'static is that tokio::spawn's signature is Send without
/// borrow , that means the lifetime of something that is moved should be infinity
///
/// Example : ---->
///
/// ```ignore
/// #[tokio::main]
/// fn main() {
///     let x = String::from("srajan saxena");
///     let y = &x;
///
///     tokio::spawn(async move {
///         println!("{}" , y);
///     })
/// }
/// ```
///
/// String : Sync
/// => &String : Send
///
/// Above example will not compile . Although its safe to &String accross threads because that
/// required Send + 'static so &String is send if you think because no one is able to mutate the
/// value but its not static
impl<S: NodeSelector + 'static> LoadBalancer<S> {
    pub fn new(pool: Pool<S>, mode: LBMode) -> Self {
        Self {
            pool: Arc::new(pool),
            mode,
        }
    }

    // The load balancer's mode encapsulate the logic of listening over an address.
    pub async fn listen(&self, address: SocketAddr) -> io::Result<()> {
        match &self.mode {
            LBMode::Transport(l4) => l4.listen(address, Arc::clone(&self.pool)).await,

            LBMode::Application(l7) => l7.listen(address, Arc::clone(&self.pool)).await,
        }
    }
}
