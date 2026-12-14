# Per-server LiveKit rooms

## Context

LiveKit only permits a single connection per room and identity and terminates
an earlier connection when a client connects a second time. This requires
clients to de-duplicate connections. When multiple lk-jwt-service instances
front a single SFU, this cannot be done purely based on the shape of transport
objects alone, however. In this case two advertised transports

```json5
{
  "type": "m.livekit",
  "url": "wss://livekit.shared.com",
  "server_name": "example.com"
}
```

and

```json5
{
  "type": "m.livekit",
  "url": "wss://livekit.shared.com",
  "server_name": "other.com"
}
```

lead to the same LiveKit room when the two services on `example.com` and
`other.com` use the same procedure for deriving LiveKit room names (which
is a server-side implementation detail under [MSC4195]). This is evidenced
by [#282].

The proper fix for this belongs on the client side. Clients need to first
de-duplicate transports based on their shape, then request SFU access tokens
and deduplicate again per SFU URL, based on the room name and participant
identity contained in the obtained tokens.

This is covered by [element-hq/matrix-rust-rtc#97] and [element-hq/element-call#4605].
Since the client fix is complex and requires new releases to propagate through
the ecosystem, we'll complement it with a partial fix on the service side that
is easier to roll out.

## Decision

When deriving LiveKit room names, the local server's [server name] is included
in the hashing. In particular,

```rust
LiveKitRoomAlias(sha256_unpadded_base64(&marshal_strings(&[
  matrix_room,
  matrix_rtc_slot,
])))
```

becomes

```rust
LiveKitRoomAlias(sha256_unpadded_base64(&marshal_strings(&[
  matrix_room,
  matrix_rtc_slot,
  server_name,
])))
```

Once we believe the client-side fix to be deployed widely enough, we may revert
this change.

## Consequences

- When multiple lk-jwt-service instances front the same SFU, each service keeps
  their token bearers (both local and remote users) in separate rooms from the
  token bearers of other services. This avoids clients that lack the client-side
  fix from colliding.
- Homeservers that implement the token endpoints from [MSC4195] themselves,
  may still cause clients that lack the client-side fix to collide.
- Clients will experience higher load because they need to use two separate
  connections to the same SFU (with different rooms) even if they contain
  the client-side fix.
- Calls running while this change is deployed are split-brained if there are
  participants that joined both before and after the deployment.

[MSC4195]: https://github.com/matrix-org/matrix-spec-proposals/pull/4195
[#282]: https://github.com/element-hq/lk-jwt-service/issues/282
[element-hq/matrix-rust-rtc#97]: https://github.com/element-hq/matrix-rust-rtc/pull/97
[element-hq/element-call#4605]: https://github.com/element-hq/element-call/pull/4605
[server name]: https://spec.matrix.org/v1.19/appendices/#server-name
