# RsLb

A load balancer written in Rust, built up step by step.

It runs in one of two modes:

- **L4 (Transport):** forwards raw TCP bytes to a backend chosen per connection.
- **L7 (Application):** an HTTP reverse proxy built on Hyper. It picks a
  backend for every HTTP request, and can terminate TLS (HTTPS) in front of
  plain-HTTP backends.

## Build & run

```sh
cargo build
cargo run
```

## Try it locally

```sh
# terminals 1-3: backends
python3 -m http.server 9001
python3 -m http.server 9002
python3 -m http.server 9003

# terminal 4: RsLb on 127.0.0.1:8080
cargo run

# terminal 5: requests are spread across the backends
curl http://127.0.0.1:8080/
```

The listen address and backend addresses are set in `crates/rslb/src/main.rs`.

## HTTPS (TLS termination)

Generate a local certificate. `certs/` is gitignored, so the key is never
committed:

```sh
mkdir -p certs
openssl req -x509 -newkey rsa:2048 \
  -keyout certs/key.pem -out certs/cert.pem \
  -days 365 -nodes -subj "/CN=localhost" \
  -addext "subjectAltName=DNS:localhost,IP:127.0.0.1"
```

Then build L7 with an HTTPS frontend in `crates/rslb/src/main.rs`:

```rust
let https = Https::new("certs/cert.pem", "certs/key.pem")?;
let l7 = L7::with_transport_security(TransportSecurity::Tls(https));
let lb = LoadBalancer::new(pool, LBMode::Application(l7));
lb.listen("127.0.0.1:8443".parse()?).await?;
```

```sh
curl --cacert certs/cert.pem https://localhost:8443/
```

The TLS acceptor is built once at startup and cloned (cheaply) into every
connection task. Backends still receive plain HTTP.

## Mutual TLS to backends

`TransportSecurity::MutualTls` terminates client TLS like `Tls`, then connects
to each backend over HTTPS with mutual TLS: rslb presents its certificate, and
verifies the backend's certificate against a CA you trust.

```rust
let mtls = Mtls::new(
    "certs/rslb.pem",        // rslb's certificate: server cert for clients, client cert for backends
    "certs/rslb.key",
    "certs/internal-ca.pem", // CA that signed the backends' certificates
)?;
let l7 = L7::with_transport_security(TransportSecurity::MutualTls(mtls));
```

Certificate requirements:

- rslb's certificate needs `extendedKeyUsage = serverAuth, clientAuth`, since
  it's used towards clients and towards backends, and must be signed by a CA
  both trust.
- Backend certificates must be signed by the CA passed to `Mtls::new` and
  include `subjectAltName = IP:127.0.0.1` (rslb connects to backends by IP).
- rslb never falls back to plain HTTP: a backend with an untrusted
  certificate, or one that doesn't speak TLS, gets a 502.

## Architecture

```
LoadBalancer<S>
├── mode: LBMode
│   ├── Transport(L4)     raw TCP forwarding
│   └── Application(L7)   Hyper HTTP reverse proxy
│         └── transport_security: Plaintext(Http) | Tls(Https) | MutualTls(Mtls)
└── pool: Arc<Pool<S>>
    ├── nodes: Vec<Node>             NodeConfig + in_flight
    ├── strategy: S: NodeSelector    RoundRobin, LeastConnections, ...
    └── total_assigned               connections (L4) / requests (L7) so far
```

- **`NodeSelector`** is the strategy trait. `Pool<S>` is generic over it, so
  the strategy is chosen at compile time with no dynamic dispatch.
- **`Arc<Pool<S>>`** is shared by every connection task. All shared mutable
  state is atomic, so no `Mutex` is needed.
- **`ActiveGuard`** increments a node's `in_flight` when a connection (L4) or
  request (L7) is assigned to it and decrements it on drop, including on early
  returns. `LeastConnections` reads these counts.
- **`total_assigned`** counts every connection (L4) or request (L7) assigned
  so far. It only grows.

## Strategies

| Strategy          | Picks                                                          |
| ----------------- | -------------------------------------------------------------- |
| `RoundRobin`      | Backends in order, wrapping around. Used by `main.rs`.         |
| `LeastConnections` | The node with the fewest in-flight connections or requests; ties go first. |
| `SmoothWeightedRoundRobin` | In proportion to each backend's weight, spread out (nginx's algorithm). |
| `Random`          | A uniformly random backend.                                    |

## Project layout

rslb is a Cargo workspace. `.git`, `Cargo.lock`, `target/` and `certs/` live at
the root; each crate lives under `crates/`.

```
Cargo.toml                      [workspace] + shared dependency versions
crates/
├── rslb-pool/                  nodes, the pool, node selection strategies   (deps: rand)
├── rslb-tls/                   TransportSecurity, Https, Mtls, TLS errors     (deps: rustls, tokio-rustls, ...)
├── rslb-proxy/                 L4, L7, ActiveGuard, LoadBalancer             (deps: rslb-pool, rslb-tls, tokio, hyper, ...)
└── rslb/                       the binary: builds a LoadBalancer and runs it
```

Dependencies point one way: `rslb -> rslb-proxy -> {rslb-pool, rslb-tls}`.
`rslb-pool` and `rslb-tls` don't depend on each other.

| File | Responsibility |
| --- | --- |
| `crates/rslb/src/main.rs` | Build the pool and load balancer, start listening. |
| `crates/rslb-proxy/src/load_balancer.rs` | `LoadBalancer<S>`: dispatches to the selected mode. |
| `crates/rslb-proxy/src/connection.rs` | `LBMode` and the shared `ActiveGuard`. |
| `crates/rslb-proxy/src/connection/l4.rs` | `L4`: TCP forwarding with `copy_bidirectional`. |
| `crates/rslb-proxy/src/connection/l7.rs` | `L7`: HTTP/HTTPS server and request forwarding. |
| `crates/rslb-pool/src/lib.rs` | `Pool<S>`: nodes, strategy, connection count. |
| `crates/rslb-pool/src/nodes.rs` | `NodeConfig` (address, weight) and `Node`. |
| `crates/rslb-pool/src/strategy.rs` | `NodeSelector` trait; declares the strategies. |
| `crates/rslb-pool/src/strategy/*.rs` | `RoundRobin`, `LeastConnections`, `SmoothWeightedRoundRobin`, `Random`. |
| `crates/rslb-tls/src/lib.rs` | `TransportSecurity { Plaintext, Tls, MutualTls }`. |
| `crates/rslb-tls/src/http.rs` | `Http`: plain HTTP, nothing to build. |
| `crates/rslb-tls/src/tls.rs` | `TlsSetup` trait: load credentials, build the acceptor. |
| `crates/rslb-tls/src/tls/setup.rs` | `TlsSetupHelper`: reads the PEM files. |
| `crates/rslb-tls/src/tls/credentials.rs` | `Credentials` and the shared `server_config()`. |
| `crates/rslb-tls/src/tls/error.rs` | `TlsError` and `MtlsError`. |
| `crates/rslb-tls/src/tls/https.rs` | `Https`: terminates client TLS. |
| `crates/rslb-tls/src/tls/mtls.rs` | `Mtls`: terminates client TLS, mTLS config for backends. |

Useful commands: `cargo build`, `cargo test --workspace`, `cargo test -p rslb-pool`,
`cargo run` (runs the `rslb` binary).

## Known limitations

- Request and response bodies are fully buffered in memory, not streamed.
- Hop-by-hop headers (`Connection` and the headers it names) are not handled.
- No timeouts and no health checks.

## Roadmap

- [x] Round-robin, least-connections, smooth weighted round-robin and random strategies
- [x] L7 HTTP forwarding
- [x] L4 TCP forwarding
- [ ] Streaming bodies
- [ ] Hop-by-hop header handling and timeouts
- [ ] Active health checks
- [ ] Metrics
- [x] TLS termination (HTTPS) in L7
- [x] mTLS from rslb to backends
