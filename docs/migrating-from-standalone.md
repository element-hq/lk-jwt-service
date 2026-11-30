# Migrating from standalone mode

This guide is for you if you've been running lk-jwt-service as a public
service that clients call directly, usually set up following an earlier
version of this README or the Element Call self-hosting guide.

## Am I running in standalone mode?

You are if **none** of `LIVEKIT_AS_REGISTRATION_FILE`, `LIVEKIT_AS_TOKEN` or
`LIVEKIT_HS_SERVER_NAME` is set. A typical standalone setup looks like this:

- lk-jwt-service is public, e.g. at `https://matrix-rtc.example.com/livekit/jwt`.
- Clients find it through `org.matrix.msc4143.rtc_foci` in
  `/.well-known/matrix/client`, or a `livekit_service_url` transport in
  Synapse's `matrix_rtc` configuration.
- `LIVEKIT_FULL_ACCESS_HOMESERVERS` lists your homeserver, several homeservers,
  or `*`.

## Timeline: what happens if I do nothing?

Your setup keeps working for now. But since lk-jwt-service 0.10.0, these are
**deprecated and will be removed in a release after Q1 2027**:

| Deprecated | Replacement |
|---|---|
| Standalone mode | Running as an application service |
| The standalone endpoints `/sfu/get`, `/get_token`, `/delegate_delayed_leave` | The Client-Server endpoints, proxied by the homeserver |
| More than one homeserver (or `*`) in `LIVEKIT_FULL_ACCESS_HOMESERVERS` | One lk-jwt-service per homeserver |
| `LIVEKIT_JWT_PORT` | `LIVEKIT_JWT_BIND` (e.g. `:8080`) |
| Advertising via `.well-known` `org.matrix.msc4143.rtc_foci` | `matrix_rtc.transports` in Synapse |

Once they're removed, clients won't be able to get tokens from a standalone
deployment, and calls on your SFU stop working.

Migrating also gets you, right away:

- **Room membership checks.** In standalone mode, the service can't verify
  that a requester is in the room.
- **Reliable call memberships.** Delegated leave events need the application
  service.
- **Support for current clients**, which request tokens through the
  homeserver.

## There is no flag day

Once you run lk-jwt-service as an application service, **the same instance
serves both the old standalone endpoints and the new ones**. Older clients
keep working through your existing public URL while newer clients use the
homeserver. You add things; you don't switch anything off until you decide
to.

| | Today (standalone) | During the transition | Once older clients are gone |
|---|---|---|---|
| lk-jwt-service | standalone | application service | application service |
| `LIVEKIT_FULL_ACCESS_HOMESERVERS` | one or more homeservers, or `*` | your homeserver only | your homeserver only |
| Synapse `matrix_rtc.transports` | none or `livekit` + `livekit_service_url` | `m.livekit` **and** `livekit` (with `url` and `livekit_service_url`) | `m.livekit` only |
| `.well-known` `rtc_foci` | yes | keep for very old clients | remove |
| Public `/livekit/jwt` route | yes | keep | remove |
| SFU webhook | maybe | yes | yes |

## Before you start: upgrade

You need **lk-jwt-service ≥ 0.10.0** and **Synapse ≥ 1.165.0**. If you're on
an older lk-jwt-service, note:

- **0.7.0** rewrote the service in Rust. It's a drop-in replacement for
  Docker images and release binaries; if you build from source, you now need
  a Rust toolchain.
- **0.8.0** fixed a security issue on the standalone endpoints
  ([GHSA-rq24-fh66-rq7x](https://github.com/element-hq/lk-jwt-service/security/advisories/GHSA-rq24-fh66-rq7x)).
  Upgrade even if you can't migrate yet.
- **0.10.0** lets users of other homeservers publish by default (this only
  applies once you run as an application service) and no longer lets
  participants update their own metadata. See the
  [release notes](https://github.com/element-hq/lk-jwt-service/releases/tag/v0.10.0).

## Steps

The steps reuse the [deployment guide](deployment.md). Only what differs for
an existing deployment is described here.

1. **Upgrade** Synapse and lk-jwt-service as above.
2. **Create the registration file** and load it in Synapse: [deployment step 2](deployment.md#2-create-the-application-service-registration).
3. **Enable the Synapse features**: `msc4502_enabled`, `msc4512_enabled` and
   `max_event_delay_duration`, as in
   [deployment step 4](deployment.md#4-configure-synapse). Keep
   `msc4143_enabled` if you have it. Restart Synapse.
4. **Add the application service variables** to your existing lk-jwt-service:
   `LIVEKIT_HS_SERVER_NAME` and `LIVEKIT_AS_REGISTRATION_FILE` (or
   `LIVEKIT_AS_TOKEN` and `LIVEKIT_HS_TOKEN`). Leave everything else in place.
   Make sure Synapse can reach the service at `proxy_url`.
5. **Narrow `LIVEKIT_FULL_ACCESS_HOMESERVERS` to your homeserver's server
   name.** Only then does the service check room membership on the old
   standalone endpoints too. Fronting several homeservers? See
   [below](#fronting-several-homeservers).
6. **Decide on remote publishing.** As soon as the service runs as an
   application service, users of other homeservers may publish on your SFU
   by default. Decide before step 4 takes effect. See the warning in
   [deployment step 3](deployment.md#3-run-lk-jwt-service).
7. **Add the SFU webhook** if you don't have one yet: [deployment step 1](deployment.md#1-configure-the-livekit-sfu).
8. **Advertise both transports** in Synapse's `matrix_rtc.transports`: add an
   `m.livekit` transport and a `url` to your `livekit` one. Both `url`s must be
   identical to `LIVEKIT_URL`. See
   [Supporting older clients](deployment.md#supporting-older-clients).
9. **Keep** the public `/livekit/jwt` route and, if you have it, the
   `.well-known` `rtc_foci` entry. You'll need them for older clients for
   now.
10. **Verify** as in [deployment step 6](deployment.md#6-verify).

### Before and after

```diff
 # lk-jwt-service environment
 LIVEKIT_URL=wss://matrix-rtc.example.com
 LIVEKIT_KEY=devkey
 LIVEKIT_SECRET=...
-LIVEKIT_FULL_ACCESS_HOMESERVERS=example.com,other.example.org
-LIVEKIT_JWT_PORT=8080
+LIVEKIT_FULL_ACCESS_HOMESERVERS=example.com
+LIVEKIT_JWT_BIND=:8080
+LIVEKIT_HS_SERVER_NAME=example.com
+LIVEKIT_AS_REGISTRATION_FILE=/run/secrets/lk-jwt-service-registration.yaml
+LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS=*        # your decision
```

```diff
 # homeserver.yaml
+app_service_config_files:
+  - /path/to/lk-jwt-service-registration.yaml
+
 experimental_features:
+  msc4502_enabled: true
+  msc4512_enabled: true
   msc4143_enabled: true
+
+max_event_delay_duration: 24h
 
 matrix_rtc:
   transports:
+    - type: m.livekit
+      url: wss://matrix-rtc.example.com
     - type: livekit
+      url: wss://matrix-rtc.example.com
       livekit_service_url: https://matrix-rtc.example.com/livekit/jwt
```

```diff
 # livekit.yaml
 room:
   auto_create: false
+webhook:
+  api_key: devkey
+  urls:
+    - http://lk-jwt-service:8080/sfu_webhook
```

## Fronting several homeservers

If your standalone service lists several homeservers in
`LIVEKIT_FULL_ACCESS_HOMESERVERS`, choose one of these per homeserver. The
trade-offs are explained in [How it works](how-it-works.md#several-homeservers-sharing-one-sfu).

- **Own lk-jwt-service, shared SFU.** Run one lk-jwt-service per homeserver,
  each following the steps above with the shared SFU's URL and API key. Point
  the SFU's webhook at one of them, and set
  `LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS` (e.g. `30`) on the others.
- **Own lk-jwt-service and own SFU.** No limitations, more to operate.
- **No MatrixRTC backend.** Users of that homeserver join calls through your
  main homeserver's SFU (the [fallback](how-it-works.md#joining-calls-when-your-homeserver-has-no-matrixrtc-backend)).
  List the homeserver in `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS` of your main
  deployment. Its users can join but not start calls, and get no delegated
  leave events.

## Later: cleaning up

Once the clients you support all request tokens through the homeserver, a
future release will announce the removal of the standalone endpoints. Then:

- Remove the `livekit` transport from `matrix_rtc.transports`; keep
  `m.livekit`.
- Remove the `org.matrix.msc4143.rtc_foci` entry from `.well-known`.
- Remove the public `/livekit/jwt` route. lk-jwt-service then only needs to be
  reachable from Synapse and the SFU.
