mod backend;
mod strategy;
mod load_balancer;
mod connection;

use std::{
    net::SocketAddr,
    sync::Arc,
};

use connection::{LBMode, L7};
use load_balancer::LoadBalancer;
use strategy::RoundRobin;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: SocketAddr = "127.0.0.1:8080".parse()?;

    let mut lb = LoadBalancer::new(
        RoundRobin::new(),
        LBMode::Application(L7),
    );

    lb.add_nodes(vec![
        "127.0.0.1:9001".parse()?,
        "127.0.0.1:9002".parse()?,
        "127.0.0.1:9003".parse()?,
    ]);

    // Shared ownership begins here.
    let lb = Arc::new(lb);

    lb.listen(address).await?;

    Ok(())
}
