# Troubleshooting

Start with the logs of lk-jwt-service (`LIVEKIT_LOG_LEVEL=debug` for more
detail), Synapse and LiveKit. [How it works](how-it-works.md) shows which
component talks to which; most problems are one broken link there.

## The service doesn't start

| Log message | Cause |
|---|---|
| `LIVEKIT_KEY* / LIVEKIT_SECRET* and LIVEKIT_URL must be set` | One of the LiveKit settings is missing or empty, e.g. an empty secret file. |
| `LIVEKIT_FULL_ACCESS_HOMESERVERS environment variable must be set …` | Still required as an application service. Set it to your homeserver's server name. |
| `The app service token(s) … and LIVEKIT_HS_SERVER_NAME must either all be set or all be left empty` | Only part of the application service configuration is set. Set `LIVEKIT_HS_SERVER_NAME` and either `LIVEKIT_AS_REGISTRATION_FILE` or both tokens. |
| `LIVEKIT_JWT_BIND and LIVEKIT_JWT_PORT must not be set together` | Remove the deprecated `LIVEKIT_JWT_PORT`. |
| `invalid key secret file format!` | `LIVEKIT_KEY_FILE` must contain exactly `key: secret`. |

## Clients don't offer calls, or can't find the SFU

- **Check `/rtc/transports`.**
  `curl -H "Authorization: Bearer <token>" https://<homeserver>/_matrix/client/v1/rtc/transports`.
  An empty list means `matrix_rtc.transports` isn't configured. Older clients
  use the unstable endpoint, which needs `experimental_features.msc4143_enabled`.
- Check that Synapse is at least 1.165.0. Older versions don't know the
  `m.livekit` type.

## Token requests fail

| Symptom | Likely cause |
|---|---|
| `404 M_UNRECOGNIZED` from Synapse on `/rtc/livekit/get_token` | Synapse doesn't forward the request: the registration file isn't loaded, `msc4512_enabled` is off, or `io.element.msc4512.proxy_prefix` is missing. |
| `502` from Synapse | Synapse can't reach `io.element.msc4512.proxy_url`. |
| ``The request `url` does not match this service's LiveKit URL`` | `url` in `matrix_rtc.transports` isn't exactly `LIVEKIT_URL`. Compare the strings, including the scheme and trailing slash. |
| `401 M_UNKNOWN_TOKEN` / `Unrecognised homeserver access token` | `hs_token` in Synapse's copy of the registration differs from the service's. |
| `Unable to verify room membership` | The service couldn't ask Synapse: check `msc4502_enabled`, the `io.element.msc4502.scopes` entry, and that the service can reach Synapse (`LIVEKIT_CS_API_URL_OVERRIDES`). |
| `Unable to resolve client-server API` | `.well-known` discovery of `LIVEKIT_HS_SERVER_NAME` failed. Set `LIVEKIT_CS_API_URL_OVERRIDES`. |
| `The request could not be authorised.` (403) | Working as intended if the user isn't in the room. Otherwise check membership as above. |
| `Unable to create room on SFU` | The service can't reach the SFU's API at `LIVEKIT_URL` (as `https://…`), or the API key and secret don't match the SFU's. |

## Users of other homeservers can't join

- Room membership: your homeserver must be in the room.
- Federation must work between the two homeservers, and both need to forward
  `/rtc/livekit/*` (the S-S endpoint on the SFU's side).
- They can join but not send audio or video: check
  `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`. See [Remote publishing](security.md#remote-publishing).

## Participants stay in the call after they've left

Delegated leave events aren't working.

- **Webhook.** The SFU's `webhook.urls` must reach `/sfu_webhook` on the
  service, and `webhook.api_key` must be `LIVEKIT_KEY`. Look for
  `SFU webhook error` in the service's log.
- **Delayed events.** Synapse needs `max_event_delay_duration`.
- **No application service.** Delegated leave needs the service to run as an
  application service.
- **Several services, one SFU.** List every service in `webhook.urls`. All of
  them must use the SFU's webhook API key.
- **Restarts.** Without `LIVEKIT_REDIS_URL`, delegated leave state is lost
  when the service restarts.

## Media doesn't flow

The token was issued, but participants can't see or hear each other. That's
between the clients and LiveKit: check that the SFU's media ports are open,
`rtc.use_external_ip`, and consider enabling TURN. See the
[LiveKit documentation](https://docs.livekit.io/home/self-hosting/deployment/).
