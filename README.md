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

The listen address and backend addresses are set in `src/main.rs`.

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

Then build L7 with an HTTPS frontend in `src/main.rs`:

```rust
let tls = Tls::new("certs/cert.pem", "certs/key.pem")?;
let l7 = L7::with_frontend_mode(FrontendMode::Https(tls));
let lb = LoadBalancer::new(pool, LBMode::Application(l7));
lb.listen("127.0.0.1:8443".parse()?).await?;
```

```sh
curl --cacert certs/cert.pem https://localhost:8443/
```

The TLS acceptor is built once at startup and cloned (cheaply) into every
connection task. Backends still receive plain HTTP. mTLS (`FrontendMode::MutualTls`)
is reserved and returns an error for now.

## Architecture

```
LoadBalancer<S>
├── mode: LBMode
│   ├── Transport(L4)     not implemented
│   └── Application(L7)   Hyper HTTP reverse proxy
│         └── frontend_mode: Http | Https(Tls) | MutualTls(Mtls)
└── pool: Arc<Pool<S>>
    ├── nodes: Vec<Backend>          BackendConfig + active_connections
    ├── strategy: S: NodeSelector    RoundRobin or LeastConnection
    └── total_connections            accepted client connections
```

- **`NodeSelector`** is the strategy trait. `Pool<S>` is generic over it, so
  the strategy is chosen at compile time with no dynamic dispatch.
- **`Arc<Pool<S>>`** is shared by every connection task. All shared mutable
  state is atomic, so no `Mutex` is needed.
- **`ActiveRequestGuard`** increments a backend's `active_connections` when a
  request is assigned to it and decrements it on drop, including on early
  returns. `LeastConnection` reads these counts.
- **`total_connections`** counts accepted client TCP connections. It only
  grows.

## Strategies

| Strategy          | Picks                                                          |
| ----------------- | -------------------------------------------------------------- |
| `RoundRobin`      | Backends in order, wrapping around. Used by `main.rs`.         |
| `LeastConnection` | The backend with the fewest active requests; ties go first.    |
| `SmoothWeightedRoundRobin` | In proportion to each backend's weight, spread out (nginx's algorithm). |
| `Random`          | A uniformly random backend.                                    |

## Project layout

| File                       | Responsibility                                        |
| -------------------------- | ----------------------------------------------------- |
| `src/main.rs`              | Build the pool and load balancer, start listening.    |
| `src/load_balancer.rs`     | `LoadBalancer<S>`: dispatches to the selected mode.   |
| `src/connection.rs`        | `LBMode`, `FrontendMode`, shared `ConnectionGuard`.   |
| `src/connection/l4.rs`     | `L4`: TCP forwarding with `copy_bidirectional`.       |
| `src/connection/l7.rs`     | `L7`: HTTP/HTTPS server and request forwarding.       |
| `src/pool.rs`              | `Pool<S>`: nodes, strategy, connection count.         |
| `src/pool/backend.rs`      | `BackendConfig` (address, weight) and `Backend`.      |
| `src/pool/strategy.rs`     | `NodeSelector` and all strategies.                    |
| `src/tls.rs`               | Declares the TLS modules.                             |
| `src/tls/credentials.rs`   | `Credentials`: certificate chain and private key.     |
| `src/tls/terminator.rs`    | `TlsTerminator` trait: build an acceptor.             |
| `src/tls/tls.rs`           | `Tls`: loads PEM files, builds the `TlsAcceptor`.     |
| `src/tls/mtls.rs`          | `Mtls` placeholder.                                   |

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
- [ ] mTLS
