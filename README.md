# lk-jwt-service

**lk-jwt-service adds MatrixRTC support with a [LiveKit](https://livekit.io)
SFU to your homeserver**, enabling voice and video calls such as Element Call.
It runs as an application service next to your
homeserver and serves the LiveKit endpoints of the Matrix Client-Server and
Server-Server API
([MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md)).
Clients ask your homeserver for access to a call; the homeserver passes the
request on to lk-jwt-service, which checks it and issues a LiveKit access
token.

[![Lint](https://github.com/element-hq/lk-jwt-service/actions/workflows/lint.yaml/badge.svg)](https://github.com/element-hq/lk-jwt-service/actions/workflows/lint.yaml)
[![Test](https://github.com/element-hq/lk-jwt-service/actions/workflows/test.yaml/badge.svg)](https://github.com/element-hq/lk-jwt-service/actions/workflows/test.yaml)
[![Docker](https://github.com/element-hq/lk-jwt-service/actions/workflows/docker.yaml/badge.svg)](https://github.com/element-hq/lk-jwt-service/actions/workflows/docker.yaml)

```mermaid
flowchart LR
    client["Matrix client"]
    hs["Your homeserver"]
    jwt["lk-jwt-service"]
    sfu["LiveKit SFU"]

    client -- "1. request token" --> hs
    hs -- "2. forward" --> jwt
    jwt -- "3. check membership" --> hs
    jwt -- "4. create room" --> sfu
    client -- "5. connect with token" --> sfu
    sfu -- "webhooks" --> jwt
```

## Documentation

**Get started**
- [Minimal example](examples/minimal): a working Synapse, LiveKit,
  lk-jwt-service and Caddy setup with Docker Compose

**Guides**
- [Deployment](docs/deployment.md): add calls to your homeserver, step by step
- [Migrating from standalone mode](docs/migrating-from-standalone.md): for
  existing deployments (deprecated, removal after Q1 2027)
- [Troubleshooting](docs/troubleshooting.md)

**Reference**
- [Configuration](docs/configuration.md): all environment variables

**Background**
- [How it works](docs/how-it-works.md): components, request flows, the
  fallback for homeservers without a MatrixRTC backend, glossary
- [Security](docs/security.md): room creation, membership checks, remote
  publishing

**Contributing**
- [Development](docs/development.md)

> [!CAUTION]
> **Running without an application service (standalone mode) is deprecated**
> since 0.10.0 and will be removed in a release after Q1 2027, together with the
> standalone endpoints and fronting several homeservers through
> `LIVEKIT_FULL_ACCESS_HOMESERVERS`. See
> [Migrating from standalone mode](docs/migrating-from-standalone.md).

## Requirements

- Synapse ≥ 1.165.0
- lk-jwt-service ≥ 0.10.0: `ghcr.io/element-hq/lk-jwt-service`, or binaries
  from the [releases](https://github.com/element-hq/lk-jwt-service/releases)
- A [LiveKit SFU](https://github.com/livekit/livekit)

> [!WARNING]
> **Your SFU serves users of other homeservers by default.** Following
> [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md)
> (remote users SHOULD be allowed to publish), any user of another homeserver
> who is in a room with your users can publish audio and video on your SFU
> (`LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS=*`). To opt out, list only the
> homeservers you want to serve, or set an empty value so remote users can
> only watch and listen. [Details](docs/security.md#remote-publishing)

## What it does

- 🔑 **Issues LiveKit access tokens** for users who are in the Matrix room of
  the call, including users of other homeservers whose requests arrive over
  federation.
- 🏗️ **Creates LiveKit rooms** on your SFU, so the SFU itself never has to
  create rooms on request.
- 🛡️ **Controls access**: checks room membership on every request and decides
  who may publish.
- ⏰ **Keeps call memberships accurate**: when a participant drops off the SFU,
  it sends their delayed leave event
  ([MSC4140](https://github.com/matrix-org/matrix-spec-proposals/pull/4140)) so
  they don't linger in the call.

## Related

- [Element Call self-hosting guide](https://github.com/element-hq/element-call/blob/main/docs/self_hosting.md):
  the full stack, including the client side
- [Synapse `matrix_rtc` configuration](https://element-hq.github.io/synapse/latest/usage/configuration/config_documentation.html#matrix_rtc)
- MSCs: [MSC4143](https://github.com/matrix-org/matrix-spec-proposals/pull/4143)
  (MatrixRTC), [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/pull/4195)
  (LiveKit transport), [MSC4140](https://github.com/matrix-org/matrix-spec-proposals/pull/4140)
  (delayed events), [MSC4502](https://github.com/matrix-org/matrix-spec-proposals/pull/4502)
  and [MSC4512](https://github.com/matrix-org/matrix-spec-proposals/pull/4512)
  (application service extensions)
