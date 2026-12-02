# Configuration

lk-jwt-service is configured with environment variables. A minimal
configuration looks like this:

```sh
LIVEKIT_URL=wss://matrix-rtc.example.com
LIVEKIT_KEY=lk-jwt-service
LIVEKIT_SECRET_FROM_FILE=/run/secrets/livekit_secret
LIVEKIT_HS_SERVER_NAME=example.com
LIVEKIT_AS_REGISTRATION_FILE=/run/secrets/lk-jwt-service-registration.yaml
```

## Required settings

### `LIVEKIT_URL`

Public WebSocket URL of the LiveKit SFU, e.g. `wss://matrix-rtc.example.com`.

It must be exactly the same string as `url` in Synapse's
`matrix_rtc.transports`, including the scheme and any trailing slash. The
service also uses it to reach the SFU's API (as `https://…`).

### `LIVEKIT_KEY` and `LIVEKIT_SECRET`

A key and secret from `keys` in the LiveKit SFU's configuration
(`livekit.yaml`). The service signs tokens with them and verifies the SFU's
webhooks, so set `webhook.api_key` in `livekit.yaml` to the same key.

Instead of the values, you can give files containing them with
`LIVEKIT_KEY_FROM_FILE` and `LIVEKIT_SECRET_FROM_FILE`, or a single file
containing `key: secret` with `LIVEKIT_KEY_FILE`. `LIVEKIT_KEY_FILE` takes
precedence over the other variables.

### `LIVEKIT_HS_SERVER_NAME`

Server name of the homeserver the service is registered with, e.g.
`example.com`: your Matrix domain, as in `server_name` in Synapse's
`homeserver.yaml` and in user IDs like `@alice:example.com`. It's not
necessarily the host Synapse runs on, such as `matrix.example.com`. The service finds the homeserver's Client-Server API through
`.well-known`, unless you set it in
[`LIVEKIT_CS_API_URL_OVERRIDES`](#livekit_cs_api_url_overrides).

### `LIVEKIT_AS_REGISTRATION_FILE`

Path to the [application service registration](#the-registration-file). The
service reads `as_token` and `hs_token` from it.

Alternatively, set both tokens directly with `LIVEKIT_AS_TOKEN` and
`LIVEKIT_HS_TOKEN`. `LIVEKIT_AS_REGISTRATION_FILE` takes precedence over them.

The service doesn't start without the tokens and `LIVEKIT_HS_SERVER_NAME`.

#### The registration file

The registration file is how a homeserver learns about an
[application service](https://spec.matrix.org/v1.19/application-service-api/#registration).
Synapse loads it through `app_service_config_files`. lk-jwt-service can read
the tokens from the same file, if you point `LIVEKIT_AS_REGISTRATION_FILE` at
it. Copy this one, apart from the tokens and `proxy_url`:

```yaml
id: lk-jwt-service
as_token: "<random token 1>"
hs_token: "<random token 2>"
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

- **`id`**: any unique name.
- **`as_token`**: the service uses it to authenticate to the homeserver.
- **`hs_token`**: the homeserver uses it to authenticate the requests it
  forwards to the service.
- **`sender_localpart`**: localpart of the service's own user. Arbitrary: the
  service joins no rooms and sends no events itself.
- **`namespaces.users`**: `regex: ".*"` lets the service act for any local
  user, to check memberships and manage delayed leave events. With
  `exclusive: false`, it neither claims nor creates users.
- **`url`**: `null`, because the service needs no room events.
- **`io.element.msc4502.scopes`**: allows membership look-ups
  ([MSC4502](https://github.com/matrix-org/matrix-spec-proposals/pull/4502)).
  Needs `msc4502_enabled` in Synapse.
- **`io.element.msc4512.proxy_prefix`**: makes the homeserver forward
  `/_matrix/client/…/rtc/livekit/*` and `/_matrix/federation/…/rtc/livekit/*`
  to the service ([MSC4512](https://github.com/matrix-org/matrix-spec-proposals/pull/4512)).
  Needs `msc4512_enabled` in Synapse.
- **`io.element.msc4512.proxy_url`**: where the homeserver reaches
  lk-jwt-service itself, i.e. the address it listens on (`LIVEKIT_JWT_BIND`,
  port 8080 by default), e.g. `http://lk-jwt-service:8080`.

The `io.element.*` names will change once MSC4502 and MSC4512 are part of the
spec.

## Recommended settings

### `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`

Whose users may **publish** audio and video on your SFU when their token
request comes in over federation. Users of other homeservers always need to be
in the room.

- Unset or empty (default): nobody. Users of other homeservers can only watch
  and listen.
- A comma-separated list of server names: only users of these homeservers.
- `*`: users of any homeserver.

[MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md)
says servers SHOULD let remote users publish and MAY restrict this. Allowing
it lets users of homeservers without their own SFU take part in calls with
your users. See [Remote publishing](security.md#remote-publishing).

### `LIVEKIT_CS_API_URL_OVERRIDES`

Comma-separated `server_name=url` pairs for homeservers whose Client-Server API
can't, or shouldn't, be found through `.well-known`. Use it to reach your
homeserver on an internal network, e.g. `example.com=http://synapse:8008`.

### `LIVEKIT_REDIS_URL`

Redis URL, e.g. `redis://redis:6379`, to keep delegated leave state across
restarts. Without it, state is kept in memory only, and delegated leave events
are lost when the service restarts. Set the password here or in
`LIVEKIT_REDIS_PASSWORD`.

## Optional settings

### `LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS`

How often, in seconds, the service asks the SFU whether participants with a
delegated leave event are still connected. A fallback for missed webhooks.
Default: `0` (off).

### `LIVEKIT_CAN_UPDATE_OWN_METADATA`

`true` lets participants change their own LiveKit name, metadata and
attributes. Calls as per
[MSC4196](https://github.com/matrix-org/matrix-spec-proposals/pull/4196) don't
need this. Default: `false`.

### `LIVEKIT_JWT_BIND`

Address to listen on, e.g. `127.0.0.1:8080`, or a path for a Unix socket.
Default: `:8080`.

### `LIVEKIT_LOG_LEVEL`

`debug`, `info`, `warn` or `error`. Default: `info`.

### `LIVEKIT_INSECURE_SKIP_VERIFY_TLS`

Set to `YES_I_KNOW_WHAT_I_AM_DOING` to skip TLS certificate checks on outgoing
requests. For testing only.

## Deprecated settings

- **`LIVEKIT_JWT_PORT`**: use `LIVEKIT_JWT_BIND`, e.g. `:8080`. Setting both
  is an error.
- **`LIVEKIT_FULL_ACCESS_HOMESERVERS`**: no longer supported and ignored,
  with a warning. Remove it. Each homeserver needs its own lk-jwt-service:
  see [Several homeservers sharing one SFU](how-it-works.md#several-homeservers-sharing-one-sfu).
