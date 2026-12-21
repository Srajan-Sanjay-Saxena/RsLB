# RsLb

A load balancer written in Rust, built up step by step.

The current version is an **HTTP (Layer 7) reverse proxy**. It accepts client
connections with Hyper, picks a backend for every HTTP request, forwards the
request and returns the backend's response. Layer 4 (raw TCP) mode exists as a
placeholder and is not implemented yet.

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

## Architecture

```
LoadBalancer<S>
├── mode: LBMode
│   ├── Transport(L4)     not implemented
│   └── Application(L7)   Hyper HTTP reverse proxy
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
| `src/connection.rs`        | `LBMode` enum and the shared `ConnectionGuard`.       |
| `src/connection/l4.rs`     | `L4`: TCP forwarding with `copy_bidirectional`.       |
| `src/connection/l7.rs`     | `L7`: Hyper server and HTTP request forwarding.       |
| `src/pool.rs`              | `Pool<S>`: nodes, strategy, connection count.         |
| `src/pool/backend.rs`      | `BackendConfig` (address, weight) and `Backend`.      |
| `src/pool/strategy.rs`     | `NodeSelector` and all strategies.                    |

## Known limitations

- Request and response bodies are fully buffered in memory, not streamed.
- Hop-by-hop headers (`Connection` and the headers it names) are not handled.
- No timeouts and no health checks.

## Roadmap

- [x] Round-robin, least-connections, smooth weighted round-robin and random strategies
- [x] L7 HTTP forwarding
- [ ] L4 TCP forwarding
- [ ] Streaming bodies
- [ ] Hop-by-hop header handling and timeouts
- [ ] Active health checks
- [ ] Metrics
- [ ] TLS termination
