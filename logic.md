# RsLb design log

Questions I asked while designing RsLb, with the answers we settled on. They
are grouped by topic, roughly in the order the project was built.

---

## 1. Strategies and generics

### What does `impl<S: NodeSelector> LoadBalancer<S>` mean?

Two things happen in that line:

- `LoadBalancer<S>` is a generic struct. `S` is a placeholder for the concrete
  strategy type, such as `LoadBalancer<RoundRobin>` or
  `LoadBalancer<LeastConnections>`.
- `<S: NodeSelector>` is a trait bound: "for every type `S` that implements
  `NodeSelector`, these methods exist on `LoadBalancer<S>`."

Writing `impl LoadBalancer<RoundRobin>` would give the methods to the
round-robin version only. The generic `impl` gives them to every strategy.

`S` is not a trait object. It's a compile-time placeholder, and Rust generates
a separate copy of the code for each concrete strategy. That's static dispatch:
no `dyn`, no vtable.

### But `NodeSelector` is implemented on the strategies, not on `LoadBalancer`?

Right, and that's why the bound exists. `RoundRobin` and `LeastConnections`
implement `NodeSelector`. When we write `LoadBalancer<RoundRobin>`, Rust sets
`S = RoundRobin` and checks that `RoundRobin: NodeSelector`. We're not
implementing `NodeSelector` for `LoadBalancer`. We're saying `LoadBalancer`
works with any strategy that implements it.

### Should `select_node` take `&mut self` or `&self`?

`&self`. Many Tokio tasks select a backend at the same time through one shared
pool. `&mut self` would need exclusive access, which means a `Mutex` around the
whole strategy. Making the round-robin index an `AtomicUsize` lets every task
call `select_node(&self)` with no lock. The trait also requires
`Send + Sync`, because the strategy is shared across threads.

### How does least-connections pick a backend?

It scans the backends and picks the one with the smallest
`in_flight`. `min_by_key` returns the first minimum, so ties go to the
earlier backend. An empty list returns `None`.

A hand-written loop works too, but these mistakes are easy to make:

- Starting the running minimum at `0` instead of `usize::MAX`.
- Comparing an `AtomicUsize` directly instead of calling `.load()`.
- Using `<=` (ties go to the last backend) instead of `<`.
- Returning `Some(0)` for an empty list, which panics when indexed.

### How does smooth weighted round-robin work, and why a `Mutex`?

It's nginx's algorithm. For every selection:

1. Add each backend's weight to its current value.
2. Pick the backend with the highest current value.
3. Subtract the total weight from the picked backend's current value.

With weights 5, 1, 1 the order is A A B A C A A. Heavy backends get their share
spread out, not in a burst.

`total_weight` and the current values have to be initialised on the first
selection, when the nodes are known, and every selection updates several values
together. Atomics can't update several values as one step, so both fields live
in one `Mutex<SmoothWrrState>`. The lock is held only for a few additions.

### Why is weight a `u32`, and what does 0 mean?

A negative weight makes no sense, so `u32`. A weight of 0 defaults to 1 in
`Node::new`. That is the only place a `NodeConfig` becomes a `Node`,
so every backend in the pool has a weight of at least 1.

### How does the random strategy stay in bounds?

`rand::rng().random_range(0..nodes.len())`. The range `0..len` excludes `len`,
so the index is always valid. In rand 0.10, `random_range` comes from the
`RngExt` trait.

---

## 2. Memory ordering

### Does `Ordering::Relaxed` mean other threads might not see the update?

No. `Relaxed` still makes every operation on that one variable atomic:

- 100 threads doing `fetch_add(1, Relaxed)` lose no increments.
- Each `fetch_add` gets a unique previous value.

What `Relaxed` doesn't give is ordering between different variables. If
thread A stores `DATA = 100` and then `READY = true`, both `Relaxed`, thread B
can see `READY == true` and still read the old `DATA`.

Our counters only need "no lost updates". They don't publish other data, so
`Relaxed` is enough. `Acquire`/`Release` would only matter if a counter were
used to signal that some other memory is ready.

---

## 3. Sharing state: Arc

### Why `Arc<LoadBalancer<S>>` (later `Arc<Pool<S>>`)?

`tokio::spawn` needs `'static` futures, so a task can't borrow a local. Each
task gets its own `Arc` clone, and all clones point to the same pool. Cloning
copies a pointer and bumps a counter. It doesn't copy the backends or the
strategy. Everything we mutate through the shared pool is atomic (or behind a
`Mutex` for SWRR), so no outer `Mutex` is needed.

### Should L4 and L7 receive the strategy, or the pool?

The pool. If the modes received `nodes` and `strategy` separately, each mode
would need to know how the load balancer is built. Instead each mode calls
`pool.pick_node()` and doesn't know whether it's round-robin or
least-connections:

- `Pool`: owns the backends and the strategy, and decides which backend is used.
- `L4`: TCP connections and raw byte forwarding.
- `L7`: HTTP requests and HTTP forwarding.

We later moved from passing `Arc<LoadBalancer<S>>` to passing `Arc<Pool<S>>`,
because the modes only need the pool.

### Where should `total_assigned` live?

In `Pool`. It describes the traffic the pool distributes, and keeping it there
means the modes don't need an extra argument. They update it through the pool.

### When do you need an `Arc` on an inner field too, like `Vec<Arc<Node>>`?

When something must keep using an item after it has been removed from its
container. Example: once health checks can remove a backend at runtime, the
list sits behind a lock. A connection that holds `&Node` into that list must
keep the read lock for the whole connection, which blocks the health checker
forever. With `Arc<Node>`, the connection clones the `Arc`, drops the lock
immediately, and the backend stays alive until its last connection finishes.

Other cases: the same backend in several route groups that must share one
counter, a hot reload that must keep counters, a task that needs just one
backend. Today the backend list never changes after startup, so
`Vec<Node>` is enough.

---

## 4. RAII guards

### What's wrong with a manual `release_backend(index)`?

Every early `return` or `?` between acquire and release skips the release, and
the counter stays incremented forever. The load balancer then thinks the
backend has a connection that no longer exists. If a client can trigger that
error path on purpose, it becomes a denial of service: least-connections stops
using a healthy backend.

### How does a guard fix it?

The guard increments the counter when it's created, and its `Drop`
decrements it. Rust runs `drop` on every exit path: normal completion, early
`return`, `?`, panic unwind, and task cancellation. There's no release call to
forget.

Things to keep in mind:

- `let _ = Guard::new(..)` drops the guard immediately. Bind it with
  `let _guard = ...`.
- `std::mem::forget` and process abort skip `drop`.
- A task that hangs forever holds its guard forever. Timeouts fix that.

### Why does the guard store `&AtomicUsize` and not `Arc<AtomicUsize>`?

The atomic gives mutability through a shared reference. The handler owns an
`Arc<Pool<S>>`, the pool owns the backends, so the borrowed counter is valid
for as long as the guard lives. The guard doesn't need its own ownership.

### Why one `ActiveGuard` for both L4 and L7?

Both modes do the same accounting: +1 to the pool's `total_assigned` and
the backend's `in_flight` on start, -1 to `in_flight` on
end. The guard lives in `connection.rs` and is used per TCP connection in L4
and per HTTP request in L7. Because the guard does the `total_assigned`
increment, the accept loops must not increment it again, or every connection
is counted twice.

---

## 5. L4 vs L7

### Do L4 and L7 handle a connection the same way?

No.

| | L4 | L7 |
| --- | --- | --- |
| Reads | Nothing, raw bytes | HTTP method, path, headers, body |
| Backend chosen | Once per TCP connection | Once per HTTP request |
| Keep-alive | All requests on a connection go to one backend | Each request can go to a different backend |
| Can change traffic | No | Yes: Host, URI, headers |
| Backend down | Client connection is dropped | Client gets a proper 502 |

The accept loop and `pool.pick_node()` are the same. Connection handling
is not, so each mode has its own handler.

### Should L7 parse HTTP by hand?

No, use Hyper. Hand parsing is fine for learning, but keep-alive, chunked
bodies and HTTP/1.1 edge cases are hard to get right. Hyper provides both the
server side (accepting client requests) and the client side (forwarding to
backends).

### What does `handle_request` do, step by step?

1. Select a backend. If the pool is empty, return 503.
2. Copy the backend's address (`SocketAddr` is `Copy`).
3. Create the guard so the counters are correct on every exit path.
4. `request.into_parts()`: split the request into metadata (`Parts`) and body
   without cloning.
5. `body.collect().await`: the body arrives in chunks; collect it into `Bytes`.
6. Rewrite the URI to `http://<backend><path_and_query>` and set the `Host`
   header to the backend.
7. `forward_request`: rebuild the request with `Full<Bytes>`, send it with the
   Hyper client, collect the response body, rebuild the response.
8. Map `ForwardError::RequestFailed` and
   `ForwardError::ResponseBodyFailed` to 502.

Hyper then writes the response back to the client.

### Why is the Hyper client cloned per request?

`service_fn` runs once per request, and HTTP/1.1 keep-alive can send many
requests on one connection. `handle_request` takes the client by value, so the
closure must clone it each time or it would only have it for the first request.
`Client::clone` is a cheap handle clone, not a copy of the connection pool.
Passing `&Client` instead is possible, but the borrow has to outlive the
returned future, so that change needs care.

### Known limitations of the current L7

- Bodies are fully buffered in memory, not streamed.
- Hop-by-hop headers (`Connection` and the headers it names) aren't removed.
- No timeouts.

---

## 6. Modes and module layout

### How do we choose L4 or L7 at runtime?

An enum with a variant per mode, and `LoadBalancer::listen` matches on it:

```rust
pub enum LBMode {
    Transport(L4),
    Application(L7),
}
```

Variant names must be unique. `enum LB { Mode(L4), Mode(L7) }` fails with
`E0428: the name Mode is defined multiple times`. `Mode` is not a keyword; any
repeated name gives that error.

### Where should `pool`, `strategy` and `backend` live?

Under `pool/`, not under `load_balancer/`. L4 and L7 use the pool directly, so
putting it under `load_balancer` would make `connection` depend on
`load_balancer` while `load_balancer` depends on `connection`. Under `pool/`
the tree matches ownership (the pool owns the backends and the strategy), and
dependencies point one way:

```
main -> load_balancer -> connection -> pool (backend, strategy)
```

---

## 7. TLS termination

### What does TLS termination mean here?

L7 accepts HTTPS from clients, decrypts it, and forwards plain HTTP to the
backends. The certificate and private key live on the load balancer only.

### Why does `Credentials` hold a `Vec` of certificates?

A certificate chain can hold several certificates: the server certificate, then
intermediate CA certificates. The server sends the chain during the handshake.
The private key is kept separately and never sent.

### Why are the root CAs in `Credentials` too?

`Credentials` holds everything loaded from PEM files: `cert_chain` and
`private_key` (who rslb is) and `trusted_cas` (whom rslb trusts).
Keeping all three together lets `Mtls` be just `{ creds, client_config }`. The
cost is that it mixes identity with trust: `Https` doesn't verify clients, so its
`trusted_cas` is always empty. `load_credentials` takes the CA path as
an `Option`: `Https` passes `None`, `Mtls` passes the backend CA.

### Why a `TlsSetup` trait (first called `TlsTerminator`)?

Both `Https` and `Mtls` read a certificate chain and private key from PEM files
and keep them as `Credentials`, so loading is a provided method on the trait
(`load_credentials`, which also loads the root CAs). Building the rustls
configuration differs, so each type implements `build_acceptor()`: `Https` builds a
`ServerConfig` for clients, and `Mtls` will build a `ClientConfig` for
connecting to backends.

It was first called `TlsTerminator`. That name stopped fitting once `Mtls`
became rslb's TLS *client* towards backends, which starts TLS and doesn't
terminate it. `TlsSetup` covers both sides.

### Why `RwLock<Option<TlsAcceptor>>`?

The acceptor starts as `None` and becomes `Some` after `build_acceptor()`. The write
lock protects that one-time initialisation. A second `build_acceptor()` returns
`AlreadyExists`. The read lock protects access in `acceptor()`, which
clones the acceptor and releases the lock before the handshake runs.

### What does "lock poisoned" mean?

A lock is poisoned when a thread panics while holding it. It's how Rust warns
that the data behind the lock may have been left half-updated. It does not
mean the write lock is currently held:

| Situation | What `.read()` does |
| --- | --- |
| A writer is holding the write lock right now | Waits until the writer drops it, then returns `Ok(guard)`. No error. |
| A writer panicked while holding the write lock (poisoned) | Returns `Err(PoisonError)` right away. The lock is free, but marked as "data may be half-updated". |

So a held lock means you wait, and a poisoned lock means a past panic. For an
`RwLock`, only a panic while holding the write guard poisons it; a reader can't
change the data.

`acceptor()` turns the `PoisonError` into an `io::Error` so `listen()`
fails with a readable error instead of panicking on `.unwrap()`. In practice it
can't happen here: nothing that can panic runs while `build_acceptor()` holds the write
guard, and the `Option` is either `None` or `Some(acceptor)`, never
half-written. Two simpler options if we want them later:

- Ignore poisoning, as `SmoothWeightedRoundRobin` does:
  `lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())`.
- Use `std::sync::OnceLock<TlsAcceptor>`, which is built for "set once, then
  read" and never poisons.

### Why is `acceptor` a required method on `TlsSetup`?

Callers get the acceptor through the trait, the same way for every TLS type. It
can't be a provided (default) method, because a default method can't read a
struct's fields: the trait doesn't know `Https` has an `acceptor` field. Making
it provided would need an extra required accessor such as
`fn acceptor(&self) -> &RwLock<Option<TlsAcceptor>>`, which isn't worth it with
one implementation. So each type writes its own `acceptor`.

### Why `clone_key()` and why clone the acceptor?

`PrivateKeyDer` isn't an ordinary `Clone` type; `clone_key()` makes an explicit
owned copy for the server config. `TlsAcceptor` shares its config through an
`Arc`, so cloning it into every connection task is cheap and doesn't rebuild
any cryptographic state. The acceptor is built once, before the accept loop.

### How does one function serve both HTTP and HTTPS?

`serve_http_connection` is generic over the stream:
`I: AsyncRead + AsyncWrite + Unpin + Send + 'static`. A plain `TcpStream` and a
`TlsStream` both satisfy that, so the HTTP code is shared. In HTTPS mode the
listener runs `acceptor.accept(stream)` first and serves HTTP over the
resulting TLS stream. ALPN advertises `http/1.1`.

### Anything that changed from the original plan?

`ServerConfig::builder()` is deprecated since rustls 0.23.49. We use
`ServerConfig::builder_with_provider(aws_lc_rs::default_provider())` followed
by `with_safe_default_protocol_versions()`.

### How is each `TransportSecurity` variant wired into L7?

`L7::listen` builds everything once, before accepting connections:

| Variant | Client side (leg 1) | Backend side (leg 2) |
| --- | --- | --- |
| `Plaintext(Http)` | no acceptor | plain HTTP client |
| `Tls(Https)` | `Https` acceptor | plain HTTP client |
| `MutualTls(Mtls)` | `Mtls` acceptor | hyper-rustls client built from `mtls.client_config()` |

`TransportSecurity::tls_setup()` returns the `Tls` or `MutualTls` setup as a
`&dyn TlsSetup`, so one code path builds the acceptor for both. That needs
`where Self: Sized` on `load_credentials`, which has no `self` and can't be
called through a trait object.

The plain and mTLS backend clients have different connector types
(`HttpConnector` vs `HttpsConnector<HttpConnector>`), so the code from the
accept loop down is generic over the connector `C`, carried in
`Upstream<C> { client, scheme }`. `scheme` is `http` or `https` and goes into
the backend URI. hyper-rustls runs `tokio_rustls::TlsConnector` on every new
backend connection and Hyper reuses those connections, so a new mTLS handshake
isn't needed for every request. `https_only()` stops rslb from falling back to
plain HTTP to a backend.

### What's next for TLS?

- A handshake timeout, so a client that connects and never sends a
  ClientHello can't hold a connection open forever (see `toDo.md`).
- Optionally, verifying client certificates on leg 1 as well. Today `Mtls`
  is mutual only towards backends; clients are not asked for a certificate.

---

## 8. Workspace

### Why move from one binary crate to a workspace?

The code was already split into modules with clear jobs, so they became
crates along the same lines:

| Crate | Contents | Third-party deps |
| --- | --- | --- |
| `rslb-pool` | `Pool`, `Node`, `NodeConfig`, `NodeSelector`, strategies | `rand` |
| `rslb-tls` | `TransportSecurity`, `Http`, `Https`, `Mtls`, `TlsSetup`, errors | `rustls`, `tokio-rustls`, `rustls-pemfile`, `thiserror` |
| `rslb-proxy` | `LBMode`, `L4`, `L7`, `ActiveGuard`, `LoadBalancer` | `tokio`, `hyper`, `hyper-util`, `hyper-rustls`, ... |
| `rslb` | `main.rs` | `tokio` |

What it gives us: the compiler enforces the boundaries (`rslb-pool` can't use
hyper, `rslb-tls` can't touch `Pool`), a change in one crate doesn't rebuild
the others, and each crate can be tested on its own (`cargo test -p
rslb-pool`). Versions are set once in the root `[workspace.dependencies]`.

One consequence: `pub(crate)` no longer reaches across crates. Anything one
crate uses from another must be `pub`, for example `Pool::pick_node`,
`Node.in_flight` and `Pool.total_assigned`, which `rslb-proxy` uses.
