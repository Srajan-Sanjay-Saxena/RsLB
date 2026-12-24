use std::net::SocketAddr;

use rslb::{LBMode, LoadBalancer, NodeConfig, Pool, RoundRobin, L7};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let address: SocketAddr = "127.0.0.1:8080".parse()?;

    // Strategy: RoundRobin, LeastConnections, SmoothWeightedRoundRobin::new(), or Random.
    let mut pool = Pool::new(RoundRobin::new());

    pool.add_nodes(vec![
        NodeConfig { address: "127.0.0.1:9001".parse()?, weight: 1 },
        NodeConfig { address: "127.0.0.1:9002".parse()?, weight: 1 },
        NodeConfig { address: "127.0.0.1:9003".parse()?, weight: 1 },
    ]);

    // Plain HTTP on both legs. For TLS, build L7 with a TransportSecurity:
    //
    //   L7::with_transport_security(TransportSecurity::Tls(
    //       Https::new("certs/cert.pem", "certs/key.pem")?,
    //   ))
    //
    //   L7::with_transport_security(TransportSecurity::MutualTls(
    //       Mtls::new("certs/rslb.pem", "certs/rslb.key", "certs/internal-ca.pem")?,
    //   ))
    let l7 = L7::new();

    // LBMode::Transport(L4::new()) forwards raw TCP instead, and
    // L4::with_transport_security(TransportSecurity::Tls(..)) terminates TLS first.
    let lb = LoadBalancer::new(
        pool,
        LBMode::Application(l7),
    );

    lb.listen(address).await?;

    Ok(())
}
