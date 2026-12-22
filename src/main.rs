mod pool;
mod load_balancer;
mod connection;
mod tls;

use std::net::SocketAddr;

use connection::{LBMode, L7};
use load_balancer::LoadBalancer;
use pool::{NodeConfig, Pool, RoundRobin};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: SocketAddr = "127.0.0.1:8080".parse()?;

    let mut pool = Pool::new(RoundRobin::new());

    pool.add_nodes(vec![
        NodeConfig { socket_address: "127.0.0.1:9001".parse()?, weight: 1 },
        NodeConfig { socket_address: "127.0.0.1:9002".parse()?, weight: 1 },
        NodeConfig { socket_address: "127.0.0.1:9003".parse()?, weight: 1 },
    ]);

    let l7 = L7::new();

    let lb = LoadBalancer::new(
        pool,
        LBMode::Application(l7),
    );

    lb.listen(address).await?;

    Ok(())
}
