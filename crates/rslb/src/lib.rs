//! RsLb: one entry point for the whole load balancer.
//!
//! The binary and any other user only need `use rslb::...`. Everything here
//! is re-exported from the workspace crates:
//!
//! | From         | What                                                        |
//! |--------------|-------------------------------------------------------------|
//! | `rslb-pool`  | `Pool`, `Node`, `NodeConfig`, `NodeSelector`, strategies    |
//! | `rslb-tls`   | `TransportSecurity`, `Http`, `Https`, `Mtls`, TLS errors    |
//! | `rslb-proxy` | `LoadBalancer`, `LBMode`, `L4`, `L7`                        |

// Pool, nodes and node selection strategies.
pub use rslb_pool::strategy::{LeastConnections, Random, SmoothWeightedRoundRobin};
pub use rslb_pool::{Node, NodeConfig, NodeSelector, Pool, RoundRobin};

// Transport security for L7.
pub use rslb_tls::tls::{MtlsError, TlsError};
pub use rslb_tls::{Http, Https, Mtls, TransportSecurity};

// The proxies and the load balancer that runs them.
pub use rslb_proxy::{LBMode, LoadBalancer, L4, L7};
