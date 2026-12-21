use std::{
    net::SocketAddr,
    sync::atomic::AtomicUsize,
};

pub struct Backend {
    pub socket_address: SocketAddr,
    pub active_connections: AtomicUsize,
}
