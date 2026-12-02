# lk-jwt-service

**lk-jwt-service adds MatrixRTC support with a [LiveKit](https://livekit.io)
SFU to your homeserver**, enabling voice and video calls such as [Element Call](https://github.com/element-hq/element-call).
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

## What it does

```mermaid
sequenceDiagram
    autonumber

    participant client as Matrix client
    participant hs as Homeserver
    participant jwt as lk-jwt-service
    participant sfu as LiveKit SFU

    client->>hs: Request token for<br>RTC session in Matrix room
    hs->>jwt: Forward request
    jwt->>hs: Verify Matrix<br>room membership
    jwt->>sfu: Create LiveKit<br>room
    jwt->>hs: Return token
    hs->>client: Forward response
    client->>sfu: Connect with token
    sfu->>jwt: Webhooks
```

- 🔑 **Issues LiveKit access tokens** for users who are in the Matrix room of
  the call, including users of other homeservers whose requests arrive over
  federation.
- 🏗️ **Creates LiveKit rooms** on your SFU, one per
  [MatrixRTC slot](docs/how-it-works.md#glossary), so the SFU itself
  never has to create them on request.
- 🛡️ **Controls access**: checks room membership on every request and decides
  who may publish.
- ⏰ **Keeps call memberships accurate**: when a participant drops off the SFU,
  it sends their delayed leave event
  ([MSC4140](https://github.com/matrix-org/matrix-spec-proposals/pull/4140)) so
  they don't linger in the call.

## Documentation

**Guides**
- [Deployment](docs/deployment.md): add calls to your homeserver, step by step,
  and upgrade an existing deployment
- [Troubleshooting](docs/troubleshooting.md)

**Reference**
- [Configuration](docs/configuration.md): all environment variables and the app
  service registration file

**Background**
- [How it works](docs/how-it-works.md): components, request flows, the
  fallback for homeservers without a MatrixRTC backend, glossary
- [Security](docs/security.md): LiveKit room creation, membership checks, remote
  publishing

**Contributing**
- [Development](docs/development.md)

> [!IMPORTANT]
> **Releases after 0.10.0 only run as an application service.** See
> [Upgrading an existing deployment](docs/deployment.md#upgrading-an-existing-deployment).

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
