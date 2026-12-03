# Troubleshooting

Start with the logs of lk-jwt-service (`LIVEKIT_LOG_LEVEL=debug` for more
detail), Synapse and LiveKit. Most problems are caused by a broken connection
between two components:

| From | To | Used for | If it's broken |
|---|---|---|---|
| Clients | Synapse | `/rtc/transports`, token requests, delayed event delegation | Clients don't offer calls. |
| Synapse | lk-jwt-service (`proxy_url`) | forwarded `/rtc/livekit/*` requests | `502` or `400` on token or delayed event delegation requests. |
| lk-jwt-service | Synapse Client-Server API | membership checks, delayed events, federation relay | `Unable to verify room membership`; participants linger. |
| lk-jwt-service | Server-Server API of the user's homeserver | OpenID verification (`/openid/userinfo`) on the legacy endpoints | `OpenIDUserInfo` error messages in the logs, clients get no tokens. |
| lk-jwt-service | SFU (`LIVEKIT_URL`) | creating LiveKit rooms | `Unable to create room on SFU`. |
| SFU | lk-jwt-service (`/sfu_webhook`) | participant events | Participants stay in the call after they've left. |
| Clients | SFU | signalling and media | Token issued, but no audio or video. |

Only Synapse and the SFU need to be public, plus lk-jwt-service's
`/livekit/jwt` route if you
[support older clients](deployment.md#supporting-older-clients).
[How it works](how-it-works.md) explains the flows.

## The service doesn't start

| Log message | Cause |
|---|---|
| `LIVEKIT_KEY* / LIVEKIT_SECRET* and LIVEKIT_URL must be set` | One of the LiveKit settings is missing or empty, e.g. an empty secret file. |
| `The app service token(s) … and LIVEKIT_HS_SERVER_NAME must be set.` | The application service configuration is missing or incomplete. Set `LIVEKIT_HS_SERVER_NAME` and either `LIVEKIT_AS_REGISTRATION_FILE` or both tokens. Upgrading from a setup without an application service? See [Upgrading](deployment.md#upgrading-an-existing-deployment). |
| `LIVEKIT_JWT_BIND and LIVEKIT_JWT_PORT must not be set together` | Remove the deprecated `LIVEKIT_JWT_PORT`. |
| `LIVEKIT_FULL_ACCESS_HOMESERVERS is no longer supported and ignored` (warning) | Remove the variable. |
| `invalid key secret file format!` | `LIVEKIT_KEY_FILE` must contain exactly `key: secret`. |

## Clients don't offer calls, or can't find the SFU

- **Check `/rtc/transports`.**
  `curl -H "Authorization: Bearer <token>" https://<homeserver>/_matrix/client/v1/rtc/transports`.
  An empty list means `matrix_rtc.transports` isn't configured.
- **Only older clients are affected?** They query the unstable endpoint
  `/_matrix/client/unstable/org.matrix.msc4143/rtc/transports` instead.
  Synapse serves it in addition to the stable endpoint, but only with
  `experimental_features.msc4143_enabled`. See
  [Supporting older clients](deployment.md#supporting-older-clients).
- Ensure that you're using at least version 1.167.0 of Synapse. Versions before
  1.165.0 don't support the stable transport type `m.livekit` and versions before
  1.167.0 don't support advertising the stable LiveKit endpoints.

## Token requests fail

| Symptom | Likely cause |
|---|---|
| ``The request `url` does not match a LiveKit SFU of this server`` | Synapse doesn't forward the request and answers it itself: the registration file isn't loaded, `msc4512_enabled` is off, or `io.element.msc4512.proxy_prefix` is missing. Nothing shows up in the service's log. |
| `502` from Synapse | Synapse can't reach `io.element.msc4512.proxy_url`. |
| ``The request `url` does not match this service's LiveKit URL`` | `url` in `matrix_rtc.transports` isn't exactly `LIVEKIT_URL`. Compare the strings, including the scheme and trailing slash. |
| `401 M_UNKNOWN_TOKEN` / `Unrecognised homeserver access token` | `hs_token` in Synapse's copy of the app service registration file differs from the service's. |
| `Unable to verify room membership` | The service couldn't verify room membership with Synapse. Check that `msc4502_enabled` is set in Synapse's configuration, that the app service registration file includes the `io.element.msc4502.scopes` entry, and that the service can actually reach Synapse's Client-Server API (either by resolving its URL from `.well-known` on `LIVEKIT_HS_SERVER_NAME`, or through an explicit override set in `LIVEKIT_CS_API_URL_OVERRIDES`). |
| `Unable to resolve client-server API` | `.well-known` discovery of `LIVEKIT_HS_SERVER_NAME` failed. Set `LIVEKIT_CS_API_URL_OVERRIDES`. |
| `Access to this room is not permitted` (403) | Working as intended if the user isn't in the room. Otherwise check the row about room membership verification above. |
| `The request could not be authorised.` (401) | If this happens on the legacy endpoints, the user's OpenID token couldn't be verified. Either the service couldn't look it up on their homeserver's Server-Server API (`OpenIDUserInfo` error messages in the service's log), or the token doesn't belong to the claimed user or homeserver (a warning in the service's log names the mismatch). |
| `Unable to create room on SFU` | The service can't reach the SFU's API at `LIVEKIT_URL` (as `https://…`), or the API key and secret don't match the SFU's. |

## Users of other homeservers can't join

| Symptom | Likely cause |
|---|---|
| `403` right after they joined the room | The service checks membership against your homeserver's view of the room, and their join may not have reached your homeserver over federation yet. This resolves itself once federation catches up. |
| `403` otherwise | At least one of your users must be in the room, and your homeserver must see the remote user as joined. |
| `502 M_UNKNOWN` | The other homeserver relays its users' token requests to your server, and that relay failed. Check that federation works between the two homeservers. |
| `404 M_UNRECOGNIZED` from their own homeserver | The other homeserver can't relay token requests. It needs its own lk-jwt-service, or Synapse ≥ 1.167.0, which relays by default. |

## Participants stay in the call after they've left

This means delegated leave events aren't working. Likely causes include:

- **Broken or missing webhook configuration.** In the SFU's configuration
  (`livekit.yaml`), `webhook.urls` must reach `/sfu_webhook` on the service,
  and `webhook.api_key` must be `LIVEKIT_KEY`. Look for `SFU webhook error`
  in the service's log.  If you're sharing the same SFU among multiple
  lk-jwt-service instances, make sure to list every service in `webhook.urls`.
  All services must use the SFU's single webhook API key.
- **Delayed events not enabled in Synapse.** Synapse needs `max_event_delay_duration`
  in its configuration to enable support for delayed events.
- **Restarts.** Without `LIVEKIT_REDIS_URL`, previously delegated delayed
  leave events are lost when the service restarts.

## Media doesn't flow

| Symptom | Likely cause |
|---|---|
| Remote users cannot send audio or video | The other homeserver has no SFU. Its users rely on the [fallback](how-it-works.md#joining-calls-when-your-homeserver-has-no-matrixrtc-backend) to publish on your SFU, which you don't allow. To allow it, set `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`. See [Remote publishing](security.md#remote-publishing) for further details. |
| Otherwise | An issue exists between the clients and the SFU. Check that the SFU's media ports are open, `rtc.use_external_ip`, and consider enabling TURN. See the [LiveKit documentation](https://docs.livekit.io/home/self-hosting/deployment/) for further information. |
