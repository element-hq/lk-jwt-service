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
   homeserver is in.** On the application service endpoints, every request is
   checked against your homeserver's view of the room (see below). On the
   standalone endpoints, only users of the homeservers in
   `LIVEKIT_FULL_ACCESS_HOMESERVERS` may cause rooms to be created.

## Room membership

| Endpoint | Membership checked? |
|---|---|
| Client-Server: `/_matrix/client/v1/rtc/livekit/*` | Always: the user must be joined to the room. |
| Server-Server: `/_matrix/federation/v1/rtc/livekit/get_token` | Always: both your homeserver and the remote user must be in the room. |
| Standalone: `/sfu/get`, `/get_token`, `/delegate_delayed_leave` (deprecated) | Only when running as an application service **and** `LIVEKIT_FULL_ACCESS_HOMESERVERS` is exactly your homeserver. |

On the standalone endpoints, the service can only check membership for rooms
your homeserver is in. With several full-access homeservers, or `*`, calls may
exist in rooms your homeserver doesn't know about, so the check is skipped.
This is one reason why fronting several homeservers is deprecated.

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

lk-jwt-service follows the SHOULD: **by default
(`LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS=*`), any user of another homeserver
who is in a room with your homeserver can publish audio and video on your
SFU.** This is what makes the
[fallback](how-it-works.md#joining-calls-when-your-homeserver-has-no-matrixrtc-backend)
work for homeservers without a MatrixRTC backend.

The cost is your SFU's bandwidth and processing. Anyone who can get into a
room with one of your users, for example a public room your homeserver has
joined, can use it.

| Setting | Effect |
|---|---|
| `*` (default) | Users of any homeserver may publish. Most helpful to the network; most use of your SFU. |
| `a.example.org,b.example.org` | Only users of the listed homeservers may publish, e.g. other homeservers you operate. |
| empty | Remote users may only subscribe: they can watch and listen, but not send audio or video. |

Regardless of this setting:

- Your own homeserver's users may always publish.
- Room membership is always checked. A remote user only gets a token for a
  room your homeserver is in and they are joined to.
- Any joined member can cause the LiveKit room to be created through a
  relayed request, since subscribers need the room to exist too. Membership,
  not this list, is the guard there.
- Delegated leave events are only managed for your own homeserver's users.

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

- Keep the registration file and the LiveKit secret out of version control.
  With Docker, pass them as
  [secrets](https://docs.docker.com/compose/how-tos/use-secrets/) or use the
  `*_FROM_FILE` variables rather than plain environment variables.
- Anyone with the `hs_token` can send requests to the service as if they were
  your homeserver. Anyone with the `as_token` can act as any of your users
  within the registration's scope. Treat both like passwords.
- `LIVEKIT_INSECURE_SKIP_VERIFY_TLS` disables certificate checks on outgoing
  requests. Never use it in production.
