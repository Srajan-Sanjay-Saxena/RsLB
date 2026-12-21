mod backend;
mod strategy;
mod load_balancer;
mod connection;

use connection::{LBMode, L7};
use load_balancer::LoadBalancer;
use strategy::RoundRobin;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut lb = LoadBalancer::new(
        RoundRobin::new(),
        LBMode::Application(L7),
    );

    lb.add_nodes(vec![
        "127.0.0.1:9001".parse()?,
        "127.0.0.1:9002".parse()?,
        "127.0.0.1:9003".parse()?,
    ]);

    for _ in 0..4 {
        if let Some(backend) = lb.select_backend() {
            println!("Selected backend: {}", backend.socket_address);
        }
    }

    Ok(())
}
