# End-to-end test suite

End-to-end test suite for lk-jwt-service. The suite drives the service
integrated as a Matrix application service against a real Synapse instance
and a real LiveKit SFU, all running as Docker containers.

The stack consists of three parts. Two independent Synapse + lk-jwt-service +
LiveKit trios, A and B, run alongside each other, so federated scenarios
can be exercised, too. The two differ in one setting: stack A's JWT service
has remote publishing switched off (default), stack B's has it switched on.
Stack A's users may publish on stack B's SFU via the S-S API but not the
other way round.

A third stack, C, consists of a Synapse and an lk-jwt-service only. Its
service fronts stack B's SFU with the same `LIVEKIT_URL` and key pair as
stack B's service, but has remote publishing switched off (default). This
allows testing several services sharing one SFU.

The homeservers serve their federation API with certificates issued by a
private test CA (`docker/certs/ca.crt`). Stack A's JWT service trusts that CA
through `SSL_CERT_FILE`, so its tests of the legacy endpoints, which verify
OpenID tokens over federation, double as the test for custom CA support.
Stack B's JWT service sets `LIVEKIT_INSECURE_SKIP_VERIFY_TLS` instead. Stack
C's JWT service trusts the CA like stack A's.

The CA and all certificates can be regenerated via `cargo xtask e2e-certs`.

```
   e2e test binary (`cargo test`, driven from the host)
        │
        │ HTTP -- Synapse C-S API & lk-jwt-service directly
        │ WebSocket -- LiveKit SFU
        │
        ▼
 ┌──────────────────────────────────────────────────────────────────────────┐
 │                                                                          │
 │   stack A                                                                │
 │   ┌───────────┐  AS/C-S API   ┌───────────────┐   Twirp  ┌───────────┐   │
 │   │ synapse-a │◀─────────────▶│ jwt-service-a │◀────────▶│ livekit-a │   │
 │   └─────┬─────┘               └───────────────┘          └───────────┘   │
 │         │                                                                │
 │         │ S-S API                                                        │
 │         ▼                                                                │
 │   stack B                                                                │
 │   ┌───────────┐  AS/C-S API   ┌───────────────┐   Twirp  ┌───────────┐   │
 │   │ synapse-b │◀─────────────▶│ jwt-service-b │◀────────▶│ livekit-b │   │
 │   └─────┬─────┘               └───────────────┘          └───────────┘   │
 │         │                                                      ▲         │
 │         │ S-S API                                              │         │
 │         ▼                                                      │         │
 │   stack C                                                      │         │
 │   ┌───────────┐  AS/C-S API   ┌───────────────┐   Twirp        │         │
 │   │ synapse-c │◀─────────────▶│ jwt-service-c │◀───────────────┘         │
 │   └───────────┘               └───────────────┘                          │
 │                                                                          │
 └──────────────────────────────────────────────────────────────────────────┘
```

All tests share a single stack: bringing it up costs minutes, so the tests never do it
themselves. `cargo xtask e2e` runs `docker compose up -d --build` once, waits
for every component to report healthy, runs the whole suite against that one
stack and finally tears it down again with `docker compose down -v`. A test
run that skips the task fails immediately with a pointer back to it, rather
than a wall of connection errors.

Because the homeservers outlive each individual test, Matrix ID localparts
are generated per registration with `unique_localpart()` rather than
hardcoded, so tests never collide on a name -- not even across repeated runs
against a stack kept alive with `--keep`.

## Running

Requires Docker (and `docker compose` or `docker-compose`).

```sh
cargo xtask e2e
```

Anything after `--` goes to `cargo test`, so a single test can be picked out
with

```sh
cargo xtask e2e -- get_token_local_sfu_succeeds
```

While iterating, `--keep` leaves the stack running afterwards so the next run
starts straight into the tests:

```sh
cargo xtask e2e --keep
cargo xtask e2e-down   # once you're done
```

`cargo xtask e2e-up` brings the stack up without running anything, which is
handy for poking at Synapse or the SFU by hand. Tests can then be run
directly, as long as they're told the stack is there:

```sh
LK_JWT_E2E_STACK_RUNNING=1 cargo test --package lk-jwt-service-e2e-tests
```
