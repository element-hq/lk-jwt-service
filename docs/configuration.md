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
`example.com`. This is your Matrix domain, as in `server_name` in Synapse's
`homeserver.yaml` and in the domain part of user IDs like `@alice:example.com`. It's not
necessarily the host Synapse runs on, such as `matrix.example.com`. The service resolves
the homeserver's Client-Server API through `.well-known` discovery, unless you apply an
explicit override in [`LIVEKIT_CS_API_URL_OVERRIDES`](#livekit_cs_api_url_overrides).

### `LIVEKIT_AS_REGISTRATION_FILE`

Path to the [application service registration file](#the-app-service-registration-file). The
service reads `as_token` and `hs_token` from it.

Alternatively, you can also set both tokens directly with `LIVEKIT_AS_TOKEN` and
`LIVEKIT_HS_TOKEN`. `LIVEKIT_AS_REGISTRATION_FILE` takes precedence over them.

The service doesn't start without the tokens and `LIVEKIT_HS_SERVER_NAME`.

#### The app service registration file

The registration file is how a homeserver learns about an
[application service](https://spec.matrix.org/v1.19/application-service-api/#registration).
Synapse loads it through its `app_service_config_files` setting. lk-jwt-service can read
the tokens from the same file, if you point `LIVEKIT_AS_REGISTRATION_FILE` at
it.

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
- **`as_token`**: used by the service to authenticate requests to the homeserver.
- **`hs_token`**: used by the homeserver to authenticate requests to the service.
- **`sender_localpart`**: localpart of the service's own user. Arbitrary because the
  service joins no rooms and sends no events itself.
- **`namespaces.users`**: `regex: ".*"` lets the service act on behalf of
  any local user, to check memberships and manage delayed leave events.
  `exclusive: false` means that it neither claims nor creates any users on its
  own.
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

Note that the `io.element.*` names will change once MSC4502 and MSC4512 are part of the
spec.

## Recommended settings

### `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`

Defines what server's users may **publish** audio and video on your SFU when their token
request comes in over federation. Tokens are only granted if the requesting user
is joined to the associated Matrix room.

- Unset or empty (default): nobody. Users of other homeservers can only watch
  and listen.
- A comma-separated list of server names: only users of these homeservers.
- `*`: users of any homeserver.

See [Remote publishing](security.md#remote-publishing) for the security implications
of using this setting.

### `LIVEKIT_CS_API_URL_OVERRIDES`

Comma-separated `server_name=url` pairs for homeservers whose Client-Server API
can't, or shouldn't, be resolved through `.well-known` discovery. You can use this
to reach your homeserver on an internal network, e.g. `example.com=http://synapse:8008`.

### `LIVEKIT_REDIS_URL`

Redis URL, e.g. `redis://redis:6379`, or `rediss://...` for TLS, to retain
delegated leave events across restarts. Without this setting, delegated events
are stored in memory only, and lost when the service restarts. If not included
in the URL, the password can be set with `LIVEKIT_REDIS_PASSWORD`. With
`rediss://`, the server certificate is verified against the system trust store,
or against the CAs from [`SSL_CERT_FILE` and `SSL_CERT_DIR`](#ssl_cert_file-and-ssl_cert_dir)
if either is set.

## Optional settings

### `LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS`

How often, in seconds, the service verifies with the SFU whether participants
with a delegated leave event are still connected. This acts as a fallback for missed
webhooks.

Default: `0` (off)

### `LIVEKIT_CAN_UPDATE_OWN_METADATA`

If set to `true`, participants can change their own LiveKit name, metadata and
attributes. Calls as per
[MSC4196](https://github.com/matrix-org/matrix-spec-proposals/pull/4196) don't
need this feature.

Default: `false`

### `LIVEKIT_JWT_BIND`

Address to listen on, e.g. `127.0.0.1:8080`, or a path for a Unix socket.

Default: `:8080`

### `LIVEKIT_LOG_LEVEL`

`debug`, `info`, `warn` or `error`.

Default: `info`

### `SSL_CERT_FILE` and `SSL_CERT_DIR`

On Linux (which includes the Docker image), use these to trust a private
certificate authority (CA) on outgoing connections, e.g. when your homeserver,
LiveKit SFU or Redis use certificates from an internal CA.

- `SSL_CERT_FILE`: path to a file with one or more CA certificates in PEM
  format.
- `SSL_CERT_DIR`: colon-separated list of directories containing CA
  certificate files in PEM format.

If either variable is set, the system's CA certificates are *not* loaded.

Default: unset

### `LIVEKIT_INSECURE_SKIP_VERIFY_TLS`

Set to `YES_I_KNOW_WHAT_I_AM_DOING` to skip TLS certificate checks on outgoing
requests. For testing only.

## Deprecated settings

- **`LIVEKIT_JWT_PORT`**: use `LIVEKIT_JWT_BIND`, e.g. `:8080`. Setting both
  variables simultaneously is invalid.
- **`LIVEKIT_FULL_ACCESS_HOMESERVERS`**: no longer supported and ignored.
  Remove it.
