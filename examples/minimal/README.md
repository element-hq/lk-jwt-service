# Minimal MatrixRTC deployment

A single-host setup of everything a homeserver needs for MatrixRTC, such as
voice and video calls:

| Service | Role | Public |
|---|---|---|
| Caddy | TLS and reverse proxy | `443`, `80` |
| Synapse | Homeserver | via Caddy on `MATRIX_DOMAIN` |
| LiveKit | SFU: forwards call media | signalling via Caddy on `RTC_DOMAIN`, media on `7881/tcp` and `50100-50200/udp` |
| lk-jwt-service | Issues LiveKit tokens on behalf of Synapse | no (only the legacy `/livekit/jwt` route for older clients) |

It is meant to get you to a working call quickly and to show how the parts
connect. It is not a hardened production setup: Synapse uses SQLite,
registration is disabled, and there is no TURN server. See
[docs/deployment.md](../../docs/deployment.md) for the reasoning behind each
setting.

CI boots this example on every relevant change and checks that the
components work together: transports, token requests through Synapse,
membership checks and LiveKit room creation. What CI can't check is your
host: DNS, certificates and open ports. That's the part this example
gives you on top: real certificates via Caddy, generated secrets, and
commented configuration you can adapt.

## Prerequisites

- A Linux host with Docker and Docker Compose and a public IP address.
- Two DNS names pointing at the host, for example `matrix.example.org` (the
  homeserver; also its server name) and `matrix-rtc.example.org` (LiveKit).
- Ports `80/tcp`, `443/tcp`, `443/udp`, `7881/tcp` and `50100-50200/udp` open
  in your firewall.
- `openssl` for generating secrets.

## Run it

```sh
./setup.sh matrix.example.org matrix-rtc.example.org
```

This renders `config/` from `templates/` and creates `.env` with random
secrets: the LiveKit API secret, the application service tokens and Synapse's
registration secret. `config/` and `.env` contain these secrets, so keep them
private.

> [!WARNING]
> **Users of other homeservers may publish on your SFU by default**
> (`REMOTE_CAN_PUBLISH=*` in `.env`). To opt out, set a comma-separated list
> of server names, or leave the value empty so remote users can only watch and
> listen. See [Remote publishing](../../docs/security.md#remote-publishing).

Then start the stack:

```sh
docker compose up -d
```

Create a user:

```sh
docker compose exec synapse register_new_matrix_user \
  -c /config/homeserver.yaml http://localhost:8008
```

## Check it

```sh
# The homeserver advertises the transports:
curl https://matrix.example.org/_matrix/client/v1/rtc/transports \
  -H "Authorization: Bearer <access token>"

# lk-jwt-service is healthy:
docker compose ps lk-jwt-service
```

Then sign in with a MatrixRTC client, such as Element Web or Element X, and
start a call. Logs of each part: `docker compose logs -f <service>`. If
something doesn't work, see
[docs/troubleshooting.md](../../docs/troubleshooting.md).

## What to change for production

- Use PostgreSQL for Synapse.
- Keep the image versions current (they are pinned in `compose.yaml`).
- Add a TURN server for users behind restrictive firewalls (LiveKit has one
  built in).
- Once you no longer need to support older clients, remove the `livekit`
  transport from `config/homeserver.yaml` and the `/livekit/jwt` route from
  the `Caddyfile`. lk-jwt-service then no longer needs to be public.
