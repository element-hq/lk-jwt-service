# Deploying lk-jwt-service

This guide adds MatrixRTC support, and with it voice and video calls, to an
existing Synapse homeserver: a LiveKit SFU, lk-jwt-service as an application
service, and the Synapse configuration that connects them. If you haven't yet, skim [How it works](how-it-works.md)
first.

Already running lk-jwt-service? See
[Upgrading an existing deployment](#upgrading-an-existing-deployment).

## What you'll end up with

| Component | Reachable from | Notes |
|---|---|---|
| LiveKit SFU | the internet | WebSocket signalling over TLS (e.g. `wss://matrix-rtc.example.com`) and media ports (UDP, TCP). |
| lk-jwt-service | Synapse and the SFU | Not public. |
| Synapse | the internet | Gains the `/rtc/transports` and `/rtc/livekit/*` endpoints. |

Steps 1–6 set this up. Many clients in use today still need a little more:
walk through [Supporting older clients](#supporting-older-clients) as well for
now.

## 0. Requirements

- **Synapse ≥ 1.165.0.**
- **lk-jwt-service ≥ 0.10.0.** Images:
  `ghcr.io/element-hq/lk-jwt-service:<version>`; binaries for amd64 and arm64
  are attached to each [release](https://github.com/element-hq/lk-jwt-service/releases).
  `latest` points at the newest release; `latest-ci` is built from `main` and
  may be unstable.
- **A LiveKit SFU** ([livekit/livekit](https://github.com/livekit/livekit)),
  with a DNS name and a TLS certificate for its WebSocket endpoint.

## 1. Configure the LiveKit SFU

Choose an API key name and generate a secret (e.g. `openssl rand -hex 32`).
lk-jwt-service uses the same pair to sign tokens and to verify webhooks.

```yaml
# livekit.yaml
port: 7880
rtc:
  tcp_port: 7881
  port_range_start: 50100
  port_range_end: 50200
  use_external_ip: true

keys:
  lk-jwt-service: <secret>        # or via the LIVEKIT_KEYS env variable

room:
  auto_create: false              # required, see below

webhook:
  api_key: lk-jwt-service         # must match LIVEKIT_KEY of lk-jwt-service
  urls:
    - http://lk-jwt-service:8080/sfu_webhook
```

- **`room.auto_create: false` is required**, so that only lk-jwt-service
  creates rooms. See [Security](security.md#room-creation).
- **The webhook** is needed for [delegated leave events](how-it-works.md#leaving-a-call-delegated-leave-events).
  Its URL only has to be reachable from the SFU, not from the internet.
- Put the SFU's WebSocket port behind your TLS reverse proxy (e.g.
  `wss://matrix-rtc.example.com` → `livekit:7880`) and open the media ports in your
  firewall. For users behind restrictive firewalls, enable LiveKit's TURN
  server. See the [LiveKit deployment docs](https://docs.livekit.io/home/self-hosting/deployment/).

## 2. Create the application service registration

Generate two random tokens (e.g. `openssl rand -hex 32` twice) and write the
registration file:

```yaml
# lk-jwt-service-registration.yaml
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
io.element.msc4512.proxy_url: "http://lk-jwt-service:8080"   # reachable from Synapse
```

Copy it as is, apart from the tokens and `proxy_url`. What each field does
is described in [Configuration](configuration.md#the-registration-file).

Both Synapse and lk-jwt-service need the tokens. The easiest way is to give
both the same file; with Docker, mount it as a
[secret](https://docs.docker.com/compose/how-tos/use-secrets/) into both
containers.

## 3. Run lk-jwt-service

```sh
docker run -p 8080:8080 \
  -e LIVEKIT_URL=wss://matrix-rtc.example.com \
  -e LIVEKIT_KEY=lk-jwt-service \
  -e LIVEKIT_SECRET_FROM_FILE=/run/secrets/livekit_secret \
  -e LIVEKIT_HS_SERVER_NAME=example.com \
  -e LIVEKIT_AS_REGISTRATION_FILE=/run/secrets/lk-jwt-service-registration.yaml \
  -e LIVEKIT_FULL_ACCESS_HOMESERVERS=example.com \
  -e LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS='*' \
  -v ./secrets:/run/secrets:ro \
  ghcr.io/element-hq/lk-jwt-service:0.10.0
```

Two things to get right:

- **`LIVEKIT_URL` must be the SFU's public URL and exactly the same string as
  `url` in Synapse's transports** (step 4). Requests with a different URL are
  rejected.
- **`LIVEKIT_FULL_ACCESS_HOMESERVERS`** is still required: set it to your
  server name only.

If Synapse is on the same internal network, let the service reach it directly
with `LIVEKIT_CS_API_URL_OVERRIDES=example.com=http://synapse:8008`. Otherwise
it finds Synapse through `.well-known`. All variables, e.g. `LIVEKIT_REDIS_URL`
to keep state across restarts, are in [Configuration](configuration.md).

> [!WARNING]
> **Users of other homeservers may publish on your SFU by default**
> (`LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS=*`). To opt out, list only the
> homeservers you want to serve, or set an empty value so remote users can
> only watch and listen. Decide before going live:
> [Remote publishing](security.md#remote-publishing).

## 4. Configure Synapse

```yaml
# homeserver.yaml
app_service_config_files:
  - /path/to/lk-jwt-service-registration.yaml

experimental_features:
  msc4502_enabled: true   # membership look-ups for lk-jwt-service
  msc4512_enabled: true   # proxying /rtc/livekit/* to lk-jwt-service

matrix_rtc:
  transports:
    - type: m.livekit
      url: wss://matrix-rtc.example.com
  # Synapse ≥ 1.167.0: tells clients the stable endpoints are available.
  advertise_msc4195_stable: true

# Delayed events (MSC4140) must be enabled for delegated leave events.
max_event_delay_duration: 24h
```

`matrix_rtc.transports` is what clients get from
`/_matrix/client/v1/rtc/transports`. With an `m.livekit` transport, clients
request tokens through Synapse, as described in
[How it works](how-it-works.md#joining-a-call). Its `url` must be identical
to `LIVEKIT_URL` (step 3), including the scheme and any trailing slash. See the
[Synapse documentation](https://element-hq.github.io/synapse/latest/usage/configuration/config_documentation.html#matrix_rtc)
for all options.

Element Call and other clients need further Synapse settings, such as rate
limits suited to calls. These are covered in the
[Element Call self-hosting guide](https://github.com/element-hq/element-call/blob/main/docs/self_hosting.md).

Restart Synapse after changing the configuration.

## 5. Networking

| From | To | Why |
|---|---|---|
| Synapse | lk-jwt-service (`proxy_url`) | forwarded `/rtc/livekit/*` requests |
| lk-jwt-service | Synapse Client-Server API | membership checks, delayed events, federation relay |
| lk-jwt-service | SFU (`LIVEKIT_URL`) | creating LiveKit rooms |
| SFU | lk-jwt-service (`/sfu_webhook`) | participant events |
| Clients | SFU | signalling and media |

None of these require lk-jwt-service to be public. Only the SFU is, behind
your TLS reverse proxy (step 1).

## 6. Verify

1. **lk-jwt-service is up.** `curl http://lk-jwt-service:8080/healthz`
   returns `200`. The Docker image has a built-in health check. At startup the
   service logs where it took the application service configuration from;
   if it doesn't, it's running without an application service.
2. **Synapse advertises the transports.**
   ```sh
   curl -H "Authorization: Bearer <access token>" \
     https://matrix.example.com/_matrix/client/v1/rtc/transports
   ```
   returns your `m.livekit` entry.
3. **Synapse forwards to lk-jwt-service.** A request to
   `/_matrix/client/v1/rtc/livekit/get_token` with an access token must not
   return `404 M_UNRECOGNIZED`. An error about the request body or room
   membership means the request reached the service.
4. **A call works.** Start a call between two users of your homeserver, then
   with a user of another homeserver. Close one client's tab without hanging
   up: the other participants should see them leave shortly after.

Something not working? See [Troubleshooting](troubleshooting.md).

## Supporting older clients

Recommended for now. Clients such as Element Call before 0.28.1 don't request
tokens through the homeserver. They call lk-jwt-service directly at a
`livekit_service_url`, using the legacy endpoints `/sfu/get` and `/get_token`.
Some of them understand `m.livekit` transports, others only the older
`livekit` type. This also affects your users: when a participant on another
homeserver uses such a client, it needs your `livekit_service_url` to watch
and listen to your users.

Add a `livekit_service_url` to the `m.livekit` transport, add a `livekit`
transport, and serve the older, unstable `/rtc/transports` endpoint too:

```yaml
# homeserver.yaml
experimental_features:
  msc4143_enabled: true   # unstable /rtc/transports

matrix_rtc:
  transports:
    - type: m.livekit
      url: wss://matrix-rtc.example.com
      livekit_service_url: https://matrix-rtc.example.com/livekit/jwt
    - type: livekit
      url: wss://matrix-rtc.example.com
      livekit_service_url: https://matrix-rtc.example.com/livekit/jwt
```

Then make lk-jwt-service public under the path of `livekit_service_url`,
stripping the prefix. With Caddy:

```caddy
matrix-rtc.example.com {
    handle_path /livekit/jwt/* {
        reverse_proxy lk-jwt-service:8080
    }
    handle {
        reverse_proxy livekit:7880
    }
}
```

With nginx:

```nginx
location /livekit/jwt/ {
    proxy_pass http://lk-jwt-service:8080/;   # trailing slash strips the prefix
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
}
```

Check it: `https://matrix-rtc.example.com/livekit/jwt/healthz` returns `200`.

Running as an application service, the service checks room membership on the
legacy endpoints too, as long as `LIVEKIT_FULL_ACCESS_HOMESERVERS` is just your
server name. Once you no longer need to support these clients, remove the
`livekit_service_url`s, the `livekit` transport, `msc4143_enabled` and the
public route.

## Upgrading an existing deployment

> [!IMPORTANT]
> **Running lk-jwt-service without an application service is deprecated** and
> will be removed in an upcoming release. You're affected if you run a version
> older than 0.7.0, or if none of `LIVEKIT_HS_SERVER_NAME`,
> `LIVEKIT_AS_REGISTRATION_FILE` and `LIVEKIT_AS_TOKEN` is set.

Upgrade to lk-jwt-service ≥ 0.10.0 and Synapse ≥ 1.165.0 first. On the way,
note that 0.8.0 fixed a
[security issue](https://github.com/element-hq/lk-jwt-service/security/advisories/GHSA-rq24-fh66-rq7x)
in this mode, and that 0.10.0 lets users of other homeservers publish by
default once the service runs as an application service (see
[step 3](#3-run-lk-jwt-service)).

Then, keeping your existing setup in place:

1. Create the registration and load it in Synapse
   ([step 2](#2-create-the-application-service-registration)).
2. Add `LIVEKIT_HS_SERVER_NAME` and `LIVEKIT_AS_REGISTRATION_FILE`, and set
   `LIVEKIT_FULL_ACCESS_HOMESERVERS` to your server name only
   ([step 3](#3-run-lk-jwt-service)):

   ```diff
    LIVEKIT_URL=wss://matrix-rtc.example.com
   -LIVEKIT_FULL_ACCESS_HOMESERVERS=example.com,other.example.org
   +LIVEKIT_FULL_ACCESS_HOMESERVERS=example.com
   +LIVEKIT_HS_SERVER_NAME=example.com
   +LIVEKIT_AS_REGISTRATION_FILE=/run/secrets/lk-jwt-service-registration.yaml
   ```

   If you listed other homeservers, they need their own lk-jwt-service:
   see [Several homeservers sharing one SFU](how-it-works.md#several-homeservers-sharing-one-sfu).
3. Enable the Synapse features and advertise an `m.livekit` transport
   ([step 4](#4-configure-synapse)), and add the SFU webhook if you don't have
   one ([step 1](#1-configure-the-livekit-sfu)).
4. Keep your public route and any `.well-known` `rtc_foci` entry: older
   clients still use them. See [Supporting older clients](#supporting-older-clients).
