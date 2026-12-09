FROM docker.io/rust:1-alpine AS builder

WORKDIR /proj

# Space-separated Cargo features to build with.
ARG CARGO_FEATURES=""

# musl-dev for the static libc, cmake/make/gcc/g++/perl/linux-headers for the
# vendored aws-lc-sys / ring C code pulled in by rustls.
RUN apk add --no-cache musl-dev cmake make gcc g++ perl linux-headers ca-certificates

# Use cargo-auditable to embed the list of crates the binaries were built from
# into the binaries themselves. The final `FROM scratch` image would otherwise
# not be compatible with SBOM generators.
#
# renovate: datasource=crate depName=cargo-auditable
ARG CARGO_AUDITABLE_VERSION=0.7.8
RUN cargo install cargo-auditable --locked --version "$CARGO_AUDITABLE_VERSION"

# Cargo needs every member's manifest present to resolve the workspace at all,
# even though the production build below only compiles the -p lk-jwt-service
# package.
COPY Cargo.toml Cargo.lock ./
COPY integration-tests/Cargo.toml integration-tests/Cargo.toml
COPY e2e-tests/Cargo.toml e2e-tests/Cargo.toml
COPY xtask/Cargo.toml xtask/Cargo.toml

# Build with stub sources first so dependency compilation lands in its own
# layer and is skipped by the Docker layer cache when only src/ changes.
RUN mkdir -p src/bin integration-tests/src e2e-tests/src xtask/src \
    && echo "fn main() {}" > src/main.rs \
    && echo "fn main() {}" > src/bin/healthcheck.rs \
    && echo "fn main() {}" > xtask/src/main.rs \
    && touch src/lib.rs integration-tests/src/lib.rs e2e-tests/src/lib.rs \
    && cargo auditable build -p lk-jwt-service --release --locked --features "$CARGO_FEATURES" \
    && rm -rf src

COPY src ./src

# Inject the version into the Cargo manifest if we're building from a release tag.
ARG RELEASE_TAG=""
COPY .github/scripts/inject-version.sh /tmp/inject-version.sh
RUN if [ -n "$RELEASE_TAG" ]; then sh /tmp/inject-version.sh "$RELEASE_TAG"; fi

# Docker preserves the source files' original mtimes, which predate the
# stub build above, so cargo would otherwise consider them unchanged and
# skip recompilation entirely.
RUN find src -name '*.rs' -exec touch {} + \
    && cargo auditable build -p lk-jwt-service --release --locked --features "$CARGO_FEATURES"
RUN cp target/release/lk-jwt-service /lk-jwt-service \
    && cp target/release/healthcheck /lk-jwt-service-healthcheck

FROM scratch

COPY --from=builder /lk-jwt-service /lk-jwt-service
COPY --from=builder /lk-jwt-service-healthcheck /lk-jwt-service-healthcheck
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/

EXPOSE 8080

CMD [ "/lk-jwt-service" ]
HEALTHCHECK --interval=30s --timeout=3s --retries=3 CMD ["/lk-jwt-service-healthcheck"]
