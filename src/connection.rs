use std::sync::atomic::{AtomicUsize, Ordering};

pub mod l4;
pub mod l7;

pub use l4::L4;
pub use l7::L7;

pub enum LBMode {
    Transport(L4),
    Application(L7),
}

/// RAII guard for one unit of work assigned to a node: a TCP connection in
/// L4, an HTTP request in L7.
///
/// Creating it increments the pool's cumulative `total_assigned` and the
/// node's `in_flight`. Dropping it decrements `in_flight`, on every exit
/// path: normal completion, early returns, and cancellation.
struct ActiveGuard<'a> {
    total_assigned: &'a AtomicUsize,
    in_flight: &'a AtomicUsize,
}

impl<'a> ActiveGuard<'a> {
    fn new(
        total_assigned: &'a AtomicUsize,
        in_flight: &'a AtomicUsize,
    ) -> Self {
        total_assigned.fetch_add(1, Ordering::Relaxed);
        in_flight.fetch_add(1, Ordering::Relaxed);

        Self {
            total_assigned,
            in_flight,
        }
    }
}

impl Drop for ActiveGuard<'_> {
    fn drop(&mut self) {
        self.in_flight.fetch_sub(1, Ordering::Relaxed);
    }
}
