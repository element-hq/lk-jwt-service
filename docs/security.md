# Security

This page summarizes what security properties lk-jwt-service protects,
and which settings you can control as an operator.

## LiveKit room creation

lk-jwt-service creates a LiveKit room on your SFU for each MatrixRTC
[slot](how-it-works.md#glossary), which the participants' media goes through.

It is important that room creation is gated by lk-jwt-service _exclusively_.
This avoids your SFU being used for arbitrary calls and is achieved by the
following:

1. **`room.auto_create: false` in the LiveKit configuration.** Otherwise
   LiveKit automatically creates a room for anyone holding a valid token.
   Note that tokens issued by lk-jwt-service never carry the `roomCreate`
   permission, as required by
   [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md).
2. **On the legacy endpoints, the service only creates LiveKit rooms for
  your own, local users.** See [Room membership](#room-membership)
  for further details.

## Room membership

Every token request is checked against your homeserver's view of the associated
Matrix room. The requesting user must be joined to it. For requests from users of
other homeservers, at least one of your local users must be in the room as well.

## Remote publishing

[MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md)
lets a call work as long as *one* participant's homeserver provides an SFU:

> Clients SHOULD use a local SFU discovered via their home server's
> `/_matrix/client/v1/rtc/transports` endpoint for publishing if possible.
> Alternatively, clients MAY also use remote SFUs discovered from other
> member's `m.rtc.member` events. This makes it possible to establish
> LiveKit-based MatrixRTC sessions if at least one member's home server
> provides an SFU.

For the tokens issued to such remote users, it says:

> `video.canPublish`: MUST be `true` when the requesting user belongs to the
> home server creating the token to allow local users to publish RTC data.
> SHOULD also be `true` if the requesting user is from a different server but
> servers MAY decide to restrict publishing rights.

**By default, lk-jwt-service doesn't let users of other homeservers publish.**
This means remote users can watch and listen, but not send audio or video
themselves. You can change this behavior with `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`:

| Setting | Effect |
|---|---|
| unset or empty (default) | Remote users may only subscribe. |
| `a.example.org,b.example.org` | Only users of the listed homeservers may publish, e.g. other homeservers you operate. |
| `*` | Users of any homeserver may publish. Most beneficial to the Matrix ecosystem but causes most load on your SFU. |

Allowing it is what makes the
[fallback](how-it-works.md#joining-calls-when-your-homeserver-has-no-matrixrtc-backend)
work for homeservers without a MatrixRTC backend. The cost is your SFU's
bandwidth and processing: anyone who can get into a room with one of your
users, for example a public room, can use it.

Regardless of this setting:

- Your own homeserver's users may always publish.
- Room membership is always checked. A remote user only gets a token for a
  room they share with at least one of your users.
- Over federation, remote users can cause a LiveKit room to be created as
  long as they share the Matrix room with at least one of your users. This
  holds even if they may only watch and listen (the default, with
  `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS` unset), since they need the room
  to exist too.
- Delegated leave events are only managed for your own homeserver's users.
- On the legacy endpoints, remote users may only subscribe.

## LiveKit access tokens

The LiveKit access tokens (JWTs) issued by the service:

- are valid for one LiveKit room, which corresponds to one MatrixRTC slot in
  one Matrix room;
- never allow creating or deleting LiveKit rooms;
- don't allow participants to change their own name, metadata or attributes,
  unless you set `LIVEKIT_CAN_UPDATE_OWN_METADATA=true`
  ([MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md)
  recommends `false`).

## Secrets

| Secret | Who needs it |
|---|---|
| LiveKit API key and secret | the SFU and lk-jwt-service |
| `as_token`, `hs_token` | Synapse and lk-jwt-service |

- Pass the tokens and the LiveKit secret to lk-jwt-service as files, e.g. as
  Docker [secrets](https://docs.docker.com/compose/how-tos/use-secrets/):
  `LIVEKIT_AS_REGISTRATION_FILE` rather than `LIVEKIT_AS_TOKEN` and
  `LIVEKIT_HS_TOKEN`, and `LIVEKIT_SECRET_FROM_FILE` rather than
  `LIVEKIT_SECRET`. Environment variables are easy to expose, e.g. through
  `docker inspect`.
- Anyone with the `hs_token` can send requests to the service as if they were
  your homeserver. Anyone with the `as_token` can act as any of your users
  within the registration's scope. Treat both like passwords.
- `LIVEKIT_INSECURE_SKIP_VERIFY_TLS` disables certificate checks on outgoing
  requests. Never use it in production.
