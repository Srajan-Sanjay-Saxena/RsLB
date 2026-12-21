mod backend;
mod strategy;
mod pool;
mod load_balancer;
mod connection;

use std::net::SocketAddr;

use connection::{LBMode, L7};
use load_balancer::LoadBalancer;
use pool::Pool;
use strategy::RoundRobin;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: SocketAddr = "127.0.0.1:8080".parse()?;

    let mut pool = Pool::new(RoundRobin::new());

    pool.add_nodes(vec![
        "127.0.0.1:9001".parse()?,
        "127.0.0.1:9002".parse()?,
        "127.0.0.1:9003".parse()?,
    ]);

    let lb = LoadBalancer::new(
        pool,
        LBMode::Application(L7),
    );

    lb.listen(address).await?;

    Ok(())
}
