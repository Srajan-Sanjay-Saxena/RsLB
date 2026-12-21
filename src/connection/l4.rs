use std::{
    io,
    net::SocketAddr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
};

use crate::{
    pool::Pool,
    strategy::NodeSelector,
};

/// Counts one TCP connection: increments the pool's cumulative
/// `total_connections` and the backend's `active_connections` when created,
/// and decrements `active_connections` when dropped.
struct ConnectionGuard<'a> {
    total_connections: &'a AtomicUsize,
    active_connections: &'a AtomicUsize,
}

impl<'a> ConnectionGuard<'a> {
    fn new(
        total_connections: &'a AtomicUsize,
        active_connections: &'a AtomicUsize,
    ) -> Self {
        total_connections.fetch_add(1, Ordering::Relaxed);
        active_connections.fetch_add(1, Ordering::Relaxed);

        Self {
            total_connections,
            active_connections,
        }
    }
}

impl Drop for ConnectionGuard<'_> {
    fn drop(&mut self) {
        self.active_connections.fetch_sub(1, Ordering::Relaxed);
    }
}

pub struct L4;

impl L4 {
    pub async fn listen<S: NodeSelector + 'static>(
        &self,
        address: SocketAddr,
        pool: Arc<Pool<S>>,
    ) -> io::Result<()> {
        let listener = TcpListener::bind(address).await?;

        println!("L4 Load Balancer listening on {address}");

        loop {
            let (client_stream, client_addr) = listener.accept().await?;

            println!("New TCP connection from {client_addr}");

            // total_connections is incremented by ConnectionGuard.
            let pool = Arc::clone(&pool);

            tokio::spawn(async move {
                Self::handle_connection(
                    client_stream,
                    pool,
                )
                .await;
            });
        }
    }

    async fn handle_connection<S: NodeSelector + 'static>(
        mut client_stream: TcpStream,
        pool: Arc<Pool<S>>,
    ) {
        // 1. Select a backend.
        let Some(backend) = pool.select_backend() else {
            eprintln!("No available backend");

            return;
        };

        let backend_address = backend.socket_address;

        println!("Selected backend: {backend_address}");

        // 2. Track this TCP connection.
        let _connection_guard = ConnectionGuard::new(
            &pool.total_connections,
            &backend.active_connections,
        );

        // 3. Connect to the selected backend.
        let mut backend_stream =
            match TcpStream::connect(backend_address).await {
                Ok(stream) => stream,

                Err(error) => {
                    eprintln!(
                        "Failed to connect to backend {backend_address}: {error}"
                    );

                    return;
                }
            };

        println!(
            "Established connection: {client_stream:?} -> {backend_address}"
        );

        // 4. Forward bytes in both directions.
        match copy_bidirectional(
            &mut client_stream,
            &mut backend_stream,
        )
        .await
        {
            Ok((client_to_backend, backend_to_client)) => {
                println!(
                    "Connection closed: {backend_address}. \
                     Client -> Backend: {client_to_backend} bytes, \
                     Backend -> Client: {backend_to_client} bytes"
                );
            }

            Err(error) => {
                eprintln!(
                    "TCP forwarding failed for {backend_address}: {error}"
                );
            }
        }
    }
}
