# Development

## Build and test

The service is written in Rust. With a [Rust toolchain](https://rustup.rs):

```sh
cargo build --release
# target/release/lk-jwt-service and target/release/healthcheck

cargo test
```

Without a local toolchain, build in a container:

```sh
docker run --rm -it -w /proj -v .:/proj docker.io/rust:1-alpine sh
apk add --no-cache musl-dev cmake make gcc g++ perl linux-headers
cargo build --release
```

## End-to-end tests

[`e2e-tests`](../e2e-tests) runs two Synapse homeservers, two LiveKit SFUs and
two instances of the service with Docker Compose, and tests the endpoints
including federation. See its [README](../e2e-tests/README.md).

The setup there is built for testing (self-signed certificates, TLS checks
disabled, event traffic to the service). For a deployment example, see
[`examples/minimal`](../examples/minimal) instead.

## Minimal example

[`examples/minimal/ci/smoke-test.sh`](../examples/minimal/ci/smoke-test.sh)
boots the [minimal example](../examples/minimal) like an operator would and
checks that the components work together. CI runs it with an image built
from the checkout:

```sh
docker build -t lk-jwt-service:dev .
LK_JWT_IMAGE=lk-jwt-service:dev examples/minimal/ci/smoke-test.sh
```

Without `LK_JWT_IMAGE`, it tests the release pinned in the example. Set
`KEEP=1` to leave the stack running for a closer look.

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
