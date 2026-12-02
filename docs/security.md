# Security

What lk-jwt-service protects, and which settings you control.

## Room creation

Only lk-jwt-service may create LiveKit rooms on your SFU. This keeps your SFU
from being used for arbitrary rooms. It requires two things:

1. **`room.auto_create: false` in the LiveKit configuration.** Otherwise
   LiveKit creates a room for anyone holding a valid token, whatever the
   service decided. Tokens issued by lk-jwt-service never carry the
   `roomCreate` permission, as required by
   [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md).
2. **The service creates rooms only for calls in Matrix rooms that your
   homeserver is in.** Every request is checked against your homeserver's
   view of the room (see below). On the legacy endpoints, only your own users
   may cause rooms to be created.

## Room membership

| Endpoint | Membership checked? |
|---|---|
| Client-Server: `/_matrix/client/v1/rtc/livekit/*` | Always: the user must be joined to the room. |
| Server-Server: `/_matrix/federation/v1/rtc/livekit/get_token` | Always: both your homeserver and the remote user must be in the room. |
| Legacy: `/sfu/get`, `/get_token`, `/delegate_delayed_leave` | Always: your homeserver and the user must be in the room. |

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

**By default, lk-jwt-service doesn't let users of other homeservers publish**:
they can watch and listen, but not send audio or video. You choose with
`LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`:

| Setting | Effect |
|---|---|
| unset or empty (default) | Remote users may only subscribe. |
| `a.example.org,b.example.org` | Only users of the listed homeservers may publish, e.g. other homeservers you operate. |
| `*` | Users of any homeserver may publish, as the MSC recommends. Most helpful to the network; most use of your SFU. |

Allowing it is what makes the
[fallback](how-it-works.md#joining-calls-when-your-homeserver-has-no-matrixrtc-backend)
work for homeservers without a MatrixRTC backend. The cost is your SFU's
bandwidth and processing: anyone who can get into a room with one of your
users, for example a public room your homeserver has joined, can use it.

Regardless of this setting:

- Your own homeserver's users may always publish.
- Room membership is always checked. A remote user only gets a token for a
  room your homeserver is in and they are joined to.
- Any joined member can cause the LiveKit room to be created through a
  relayed request, since subscribers need the room to exist too. Membership,
  not this list, is the guard there.
- Delegated leave events are only managed for your own homeserver's users.
- On the legacy endpoints, remote users may only subscribe.

## Tokens and permissions

Tokens issued by the service:

- are valid for one LiveKit room, which corresponds to one call in one Matrix
  room;
- never allow creating or deleting rooms;
- don't allow participants to change their own name, metadata or attributes,
  unless you set `LIVEKIT_CAN_UPDATE_OWN_METADATA=true`
  ([MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md)
  recommends `false`).

## Secrets

| Secret | Who needs it |
|---|---|
| LiveKit API key and secret | the SFU and lk-jwt-service |
| `as_token`, `hs_token` | Synapse and lk-jwt-service (via the registration file) |

- With Docker, pass the registration file and the LiveKit secret as
  [secrets](https://docs.docker.com/compose/how-tos/use-secrets/) or use the
  `*_FROM_FILE` variables rather than plain environment variables.
- Anyone with the `hs_token` can send requests to the service as if they were
  your homeserver. Anyone with the `as_token` can act as any of your users
  within the registration's scope. Treat both like passwords.
- `LIVEKIT_INSECURE_SKIP_VERIFY_TLS` disables certificate checks on outgoing
  requests. Never use it in production.
