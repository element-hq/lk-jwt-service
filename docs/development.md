# Development

## Build and test

The service is written in Rust. With a [Rust toolchain](https://rustup.rs)
installed, you can build it and run the tests via:

```sh
cargo build --release
# target/release/lk-jwt-service and target/release/healthcheck

cargo test                               # unit tests
(cd integration-tests && cargo test)     # integration tests
cargo xtask e2e                          # end-to-end tests, needs Docker
```

- [`integration-tests`](../integration-tests) run the service binary against
  a fake homeserver, SFU and Redis. See the [README](../integration-tests/README.md)
  for more details.
- [`e2e-tests`](../e2e-tests) run three Synapse homeservers, two LiveKit SFUs
  and three instances of the service (two of them sharing an SFU) with Docker
  Compose, and test all endpoints, including federation. See the [README](../e2e-tests/README.md)
  for further information. The configuration files in [`e2e-tests/docker`](../e2e-tests/docker)
  include comments and are a good reference for setting up a deployment.

## Local stack with Element Call

To try changes with real clients, use the development backend of
[Element Call](https://github.com/element-hq/element-call#backend). Its
`docker-compose-dev.yml` runs two federated Synapse homeservers, LiveKit SFUs,
Element Web and lk-jwt-service (the `auth-service` and `auth-service-1`
containers, already set up as application services).

To run your local version there, build an image and use it in place of the
released one:

```sh
docker build -t lk-jwt-service:dev .
# In element-call/docker-compose-dev.yml, set the auth-service image to
# lk-jwt-service:dev, then:
cd ../element-call
docker compose -f docker-compose-dev.yml up
```

Your browser needs to trust the development CA
([`backend/dev_tls_local-ca.crt`](https://github.com/element-hq/element-call/blob/main/backend/dev_tls_local-ca.crt)
in the Element Call repository). See its README for details.

## Docker image tags

- `latest`: the newest [release](https://github.com/element-hq/lk-jwt-service/releases).
- `latest-ci`: built from every commit to `main`. Picks up changes immediately
  but may be unstable.
- `<version>`, e.g. `0.10.0`: a specific release.

## ADRs

This repository uses Architecture Decision Records (ADRs) which are tracked in
the [`adr`](../adr) folder.
