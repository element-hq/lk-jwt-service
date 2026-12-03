# Deploying lk-jwt-service

This guide adds MatrixRTC support, and with it voice and video calls, to an
existing Synapse homeserver. This includes a LiveKit SFU, lk-jwt-service as
an application service, and the Synapse configuration that connects them.
Details on how the different components interact may be found in
[How it works](how-it-works.md).

Already running lk-jwt-service? See
[Upgrading an existing deployment](#upgrading-an-existing-deployment).

## What you'll end up with

| Component | Reachable from | Notes |
|---|---|---|
| LiveKit SFU | the internet | WebSocket signalling over TLS (e.g. `wss://matrix-rtc.example.com`) and media ports (UDP, TCP). |
| lk-jwt-service | Synapse and the SFU | Not public. Needs to reach Synapse's Client-Server API and the SFU. If you [support older clients](#supporting-older-clients), the Server-Server API of your own and other homeservers needs to be reachable, too. |
| Synapse | the internet | Gains the `/rtc/transports` and `/rtc/livekit/*` endpoints. |

Steps 1–5 below will walk you through achieving this setup. Note, however, that many
clients in use today don't yet support the latest MatrixRTC specification. Therefore,
it is recommended to also work through [Supporting older clients](#supporting-older-clients)
for now.

## 0. Requirements

- **Synapse ≥ 1.167.0.**
- **lk-jwt-service 0.11.0 or later.** Docker images can be obtained from
  `ghcr.io/element-hq/lk-jwt-service:<version>`. The `latest` tag points
  at the newest release whereas `latest-ci` is built from `main` and
  may be unstable. Binaries for amd64 and arm64 are attached to each
  [release](https://github.com/element-hq/lk-jwt-service/releases).
- **A LiveKit SFU** ([livekit/livekit](https://github.com/livekit/livekit)),
  with a DNS name and a TLS certificate for its WebSocket endpoint.

## 1. Configure the LiveKit SFU

Choose an API key name and generate a secret (e.g. via `openssl rand -hex 32`).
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
  auto_create: false              # recommended, see below

webhook:
  api_key: lk-jwt-service         # must match LIVEKIT_KEY of lk-jwt-service
  urls:
    - http://lk-jwt-service:8080/sfu_webhook
```

- **`room.auto_create: false` is recommended**, so that only lk-jwt-service
  creates LiveKit rooms. See [Security](security.md#livekit-room-creation).
- **The webhook** is needed for [delegated leave events](how-it-works.md#leaving-a-call-delegated-leave-events).
  Its URL only has to be reachable from the SFU, not from the internet.
- Put the SFU's WebSocket port behind your TLS reverse proxy (e.g.
  `wss://matrix-rtc.example.com` → `livekit:7880`) and open the media ports in your
  firewall. For users behind restrictive firewalls, enable LiveKit's TURN
  server. See also the [LiveKit deployment docs](https://docs.livekit.io/home/self-hosting/deployment/).

## 2. Create the application service registration

Generate two random tokens (e.g. by calling `openssl rand -hex 32` twice) and write the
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
io.element.msc4512.proxy_url: "http://lk-jwt-service:8080"   # lk-jwt-service, as reachable from Synapse
```

You may copy the above snippet as is, apart from the tokens and `proxy_url`.
An explanation of what the different properties achieve, can be found on the
[Configuration page](configuration.md#the-app-service-registration-file).

The two tokens are required by both Synapse and lk-jwt-service. The easiest
way to share them between these two is to supply the app service configuration
file in `LIVEKIT_AS_REGISTRATION_FILE` when starting lk-jwt-service. With Docker,
you can mount the file as a [secret](https://docs.docker.com/compose/how-tos/use-secrets/) into both containers.

## 3. Run lk-jwt-service

```sh
docker run -p 8080:8080 \
  -e LIVEKIT_URL=wss://matrix-rtc.example.com \
  -e LIVEKIT_KEY=lk-jwt-service \
  -e LIVEKIT_SECRET_FROM_FILE=/run/secrets/livekit_secret \
  -e LIVEKIT_HS_SERVER_NAME=example.com \
  -e LIVEKIT_AS_REGISTRATION_FILE=/run/secrets/lk-jwt-service-registration.yaml \
  -v ./secrets:/run/secrets:ro \
  ghcr.io/element-hq/lk-jwt-service:latest
```

**`LIVEKIT_URL` must be the SFU's public URL and exactly the same string as
`url` in Synapse's transports** ([step 4](#4-configure-synapse)).

**`LIVEKIT_HS_SERVER_NAME` is your Matrix domain**, the `server_name` from
Synapse's `homeserver.yaml` (which is the domain part in e.g. `@alice:example.com`),
not the host Synapse runs on.

If Synapse is on the same internal network, you can let lk-jwt-service reach it directly
with `LIVEKIT_CS_API_URL_OVERRIDES=example.com=http://synapse:8008`. Otherwise
it will try to resolve Synapse through `.well-known` discovery.

For details on further available configuration options for lk-jwt-service, see [Configuration](configuration.md).

> [!TIP]
> **By default, users of other homeservers can only watch and listen on your SFU
> but not publish media themselves.** To allow users on homeservers without an SFU
> to use your own SFU as a fallback for publishing, set `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`.
> Further details can be found under [Remote publishing](security.md#remote-publishing).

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
  # Lets clients know that Synapse supports the stable form of the LiveKit endpoints which
  # is included in lk-jwt-service 0.10.0 and above.
  advertise_msc4195_stable: true

# Delayed events (MSC4140) must be enabled for delegated leave events.
max_event_delay_duration: 24h
```

The `matrix_rtc.transports` setting determines what clients receive on
`/_matrix/client/v1/rtc/transports`. Details on the flow by which clients
obtain and use tokens can be found in [How it works](how-it-works.md#connecting-to-a-local-sfu).
Note that `url` must be identical to `LIVEKIT_URL` ([step 3](#3-run-lk-jwt-service)),
including the scheme and any trailing slash. See the
[Synapse documentation](https://element-hq.github.io/synapse/latest/usage/configuration/config_documentation.html#matrix_rtc)
for all available options.

Element Call and other clients need further Synapse settings, such as rate
limits suited to calls. These are covered in the
[Element Call self-hosting guide](https://github.com/element-hq/element-call/blob/main/docs/self_hosting.md).

Make sure to restart Synapse after changing its configuration.

## 5. Verify

1. **lk-jwt-service is up.** `curl http://lk-jwt-service:8080/healthz`
   returns `200`. The Docker image has a built-in health check.
2. **Synapse advertises the transports.**
   ```sh
   curl -H "Authorization: Bearer <access token>" \
     https://matrix.example.com/_matrix/client/v1/rtc/transports
   ```
   returns your `m.livekit` entry.
3. **Synapse forwards to lk-jwt-service.** Send a request to
   `/_matrix/client/v1/rtc/livekit/get_token` with an access token and check
   that it shows up in lk-jwt-service's log (with `LIVEKIT_LOG_LEVEL=debug`).
4. **A call works.** Start a call between two users of your homeserver, then
   with a user of another homeserver. Close one client's tab without hanging
   up. The other participants should see them leave shortly after.

Anything not working? See [Troubleshooting](troubleshooting.md).

## Supporting older clients

Some clients and servers might only support the unstable `livekit` transport
type from earlier versions of [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/pull/4195). Some implementations
might also not yet support the Client-Server and Server-Server endpoints
and still rely on calling the legacy `/sfu/get` and `/get_token` endpoints
on lk-jwt-service directly.

To ensure these clients and servers can interact with your own server,
add the `livekit_service_url` parameter as well as the `livekit` transport
to your Synapse configuration. Additionally, make sure to also serve the
unstable `/rtc/transports` endpoint.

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

Additionally, expose lk-jwt-service publicly so that older clients can reach it
without going through Synapse. This must happen under the path given in
`livekit_service_url`.

As an example, with Caddy you could achieve this via:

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

With nginx, on the other hand, the setup would look as follows:

```nginx
location /livekit/jwt/ {
    proxy_pass http://lk-jwt-service:8080/;   # trailing slash strips the prefix
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
}
```

Once applied, verify the setup by checking that `https://matrix-rtc.example.com/livekit/jwt/healthz` returns `200`.

## Upgrading an existing deployment

> [!IMPORTANT]
> **Releases starting from 0.11.0 only run as an application service** and don't
> run without `LIVEKIT_HS_SERVER_NAME` and the application service tokens.
> You're affected by this if none of `LIVEKIT_HS_SERVER_NAME`,
> `LIVEKIT_AS_REGISTRATION_FILE` and `LIVEKIT_AS_TOKEN` is set in your
> deployment, or if you run a version older than 0.7.0.

To migrate your deployment, perform the following steps:

1. Create the app service registration file and load it in Synapse
   ([step 2](#2-create-the-application-service-registration)).
2. Add `LIVEKIT_HS_SERVER_NAME` and `LIVEKIT_AS_REGISTRATION_FILE`, and remove
   `LIVEKIT_FULL_ACCESS_HOMESERVERS` ([step 3](#3-run-lk-jwt-service)):

   ```diff
    LIVEKIT_URL=wss://matrix-rtc.example.com
   -LIVEKIT_FULL_ACCESS_HOMESERVERS=example.com
   +LIVEKIT_HS_SERVER_NAME=example.com
   +LIVEKIT_AS_REGISTRATION_FILE=/run/secrets/lk-jwt-service-registration.yaml
   ```

   If you previously listed other homeservers in `LIVEKIT_FULL_ACCESS_HOMESERVERS`,
   their users can now only watch and listen on your SFU. Their own homeserver will need
   its own lk-jwt-service for them to be able to start calls. Note that an SFU may be shared
   among multiple servers as described in [Several homeservers sharing one SFU](how-it-works.md#several-homeservers-sharing-one-sfu).

   If you're already running lk-jwt-service as an application service on 0.10.0, you only
   need to remove `LIVEKIT_FULL_ACCESS_HOMESERVERS`. Note that 0.10.0 let users
   of any other homeserver publish on your SFU by default whereas 0.11.0 disables remote
   publishing by default. If you want to allow remote publishing, set
   `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`.
3. Enable the Synapse features and advertise an `m.livekit` transport
   ([step 4](#4-configure-synapse)). Also add the SFU webhook if you don't
   already have one ([step 1](#1-configure-the-livekit-sfu)).
4. Keep your public route and any `rtc_foci` entry in `.well-known`. Older
   clients may still use them. See [Supporting older clients](#supporting-older-clients).

Note that participants in calls that are running during the upgrade may have to rejoin.
