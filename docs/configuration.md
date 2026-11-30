# Configuration

lk-jwt-service is configured with environment variables. The "Applies to"
column says whether a setting affects the application service endpoints
(proxied by the homeserver), the deprecated standalone endpoints, or both.

## LiveKit connection

| Variable | Required | Default | Applies to | Description |
|---|---|---|---|---|
| `LIVEKIT_URL` | ✅ | | both | Public WebSocket URL of the LiveKit SFU, e.g. `wss://matrix-rtc.example.com`. Returned to clients and used for LiveKit API calls (as `https://…`). Must be identical to `url` in Synapse's `matrix_rtc.transports`. |
| `LIVEKIT_KEY` / `LIVEKIT_KEY_FROM_FILE` | ✅ | | both | LiveKit API key, or a file containing it. |
| `LIVEKIT_SECRET` / `LIVEKIT_SECRET_FROM_FILE` | ✅ | | both | LiveKit API secret, or a file containing it. |
| `LIVEKIT_KEY_FILE` | | | both | A file with `key: secret`, as an alternative to the two above. Takes precedence over them. |

The same key must be the SFU's `webhook.api_key`.

## Application service

Either set `LIVEKIT_AS_REGISTRATION_FILE`, or both `LIVEKIT_AS_TOKEN` and
`LIVEKIT_HS_TOKEN`, together with `LIVEKIT_HS_SERVER_NAME`. Setting only some
of them is an error. Setting none runs the service in the deprecated
standalone mode.

| Variable | Default | Description |
|---|---|---|
| `LIVEKIT_HS_SERVER_NAME` | | Server name of the homeserver the service is registered with. Its Client-Server API must be discoverable via `.well-known`, or set in `LIVEKIT_CS_API_URL_OVERRIDES`. |
| `LIVEKIT_AS_REGISTRATION_FILE` | | Path to the application service registration file. The tokens are read from it. Takes precedence over the two variables below. |
| `LIVEKIT_AS_TOKEN` | | Token the service uses to authenticate to the homeserver (`as_token` in the registration). |
| `LIVEKIT_HS_TOKEN` | | Token the homeserver uses to authenticate to the service (`hs_token` in the registration). |
| `LIVEKIT_CS_API_URL_OVERRIDES` | | Comma-separated `server_name=url` pairs for homeservers whose Client-Server API can't be, or shouldn't be, found through `.well-known`, e.g. `example.com=http://synapse:8008` to reach Synapse on an internal network. |

## Application service registration

The registration file is read by both Synapse (`app_service_config_files`)
and lk-jwt-service (`LIVEKIT_AS_REGISTRATION_FILE`).

```yaml
id: lk-jwt-service
as_token: "<random>"
hs_token: "<random>"
sender_localpart: _lk_jwt_service
namespaces:
  users:
    - exclusive: false
      regex: ".*"
url: null
io.element.msc4502.scopes: ["urn:matrix:client:io.element.msc4502:rooms:is_joined"]
io.element.msc4512.proxy_prefix: "rtc/livekit"
io.element.msc4512.proxy_url: "http://lk-jwt-service:8080"
```

| Field | Description |
|---|---|
| `id` | Any unique name for the registration. |
| `as_token` | Token lk-jwt-service uses to authenticate to Synapse. |
| `hs_token` | Token Synapse uses to authenticate the requests it forwards to lk-jwt-service. |
| `sender_localpart` | Localpart of the application service's own user. The service doesn't use it to send events. |
| `namespaces.users` | `regex: ".*"` lets the service act for any local user, to check memberships and manage delayed leave events. `exclusive: false`: it doesn't claim these users, and creates none. |
| `url` | `null`: the service needs no room events, so Synapse sends none. |
| `io.element.msc4502.scopes` | Must contain `urn:matrix:client:io.element.msc4502:rooms:is_joined` for membership look-ups ([MSC4502](https://github.com/matrix-org/matrix-spec-proposals/pull/4502)). Needs `msc4502_enabled` in Synapse. |
| `io.element.msc4512.proxy_prefix` | `rtc/livekit`: Synapse forwards `/_matrix/client/…/rtc/livekit/*` and `/_matrix/federation/…/rtc/livekit/*` ([MSC4512](https://github.com/matrix-org/matrix-spec-proposals/pull/4512)). Needs `msc4512_enabled` in Synapse. |
| `io.element.msc4512.proxy_url` | Where Synapse forwards those requests: the service's address as reachable from Synapse. |

The `io.element.*` identifiers are unstable because MSC4502 and MSC4512 aren't
part of the spec yet. They'll change once they are.

## Access control

See [Security](security.md) for the reasoning behind these.

| Variable | Required | Default | Applies to | Description |
|---|---|---|---|---|
| `LIVEKIT_FULL_ACCESS_HOMESERVERS` | ✅ | | standalone | Comma-separated server names whose users may cause LiveKit rooms to be created through the standalone endpoints. Set it to your homeserver's server name only: then the standalone endpoints check room membership too. Listing more than one, or `*`, is deprecated. The application service endpoints ignore it. |
| `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS` | | `*` | application service | Comma-separated server names whose users may **publish** when their token request comes in over federation. `*` means anyone; an empty value means nobody (they get subscribe-only tokens). See [Remote publishing](security.md#remote-publishing). |
| `LIVEKIT_CAN_UPDATE_OWN_METADATA` | | `false` | both | `true` lets participants change their own LiveKit name, metadata and attributes. |

## Delegated leave events and state

| Variable | Default | Description |
|---|---|---|
| `LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS` | `0` (off) | How often (seconds) the service checks with the SFU that participants with a delegated leave event are still connected. A fallback for missed webhooks; needed if the SFU's webhook goes to a different lk-jwt-service. |
| `LIVEKIT_REDIS_URL` | | Redis URL, e.g. `redis://redis:6379`. Persists delegated leave state across restarts. Without it, state is kept in memory. |
| `LIVEKIT_REDIS_PASSWORD` | | Redis password, if you prefer not to put it in the URL. |

## Networking and logging

| Variable | Default | Description |
|---|---|---|
| `LIVEKIT_JWT_BIND` | `:8080` | Address to listen on, e.g. `127.0.0.1:8080`, or a path for a Unix socket. |
| `LIVEKIT_LOG_LEVEL` | `info` | `debug`, `info`, `warn` or `error`. |
| `LIVEKIT_INSECURE_SKIP_VERIFY_TLS` | | Set to `YES_I_KNOW_WHAT_I_AM_DOING` to skip TLS certificate checks on outgoing requests. For testing only. |

## Deprecated

| Variable | Replacement |
|---|---|
| `LIVEKIT_JWT_PORT` | `LIVEKIT_JWT_BIND` (e.g. `:8080`). Setting both is an error. |
| Several entries or `*` in `LIVEKIT_FULL_ACCESS_HOMESERVERS` | One lk-jwt-service per homeserver. See [Migrating](migrating-from-standalone.md#fronting-several-homeservers). |
