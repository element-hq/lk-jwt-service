# How it works

This page explains how lk-jwt-service fits between Matrix clients, your
homeserver and a LiveKit SFU. Read it before you deploy, and come back to it
when something doesn't work: most problems are a broken link in one of the
paths below.

## The components

```mermaid
flowchart LR
    client["Matrix client<br/>(e.g. Element Call)"]
    hs["Your homeserver<br/>(Synapse)"]
    jwt["lk-jwt-service<br/>(application service)"]
    sfu["LiveKit SFU"]
    remote["Other homeservers"]

    client -- "Client-Server API" --> hs
    remote -- "Server-Server API" --> hs
    hs -- "proxies /rtc/livekit/*" --> jwt
    jwt -- "membership checks,<br/>delayed events" --> hs
    jwt -- "creates rooms" --> sfu
    sfu -- "webhooks" --> jwt
    client <-- "media (WebRTC)" --> sfu
```

- **Matrix client.** Finds out which SFU to use, asks its homeserver for a
  token, and then sends and receives audio and video through the SFU.
- **Homeserver.** Advertises the SFU to its clients (`/rtc/transports`) and
  passes token requests on to lk-jwt-service. It doesn't need to know
  anything about LiveKit.
- **lk-jwt-service.** Checks that the requester may join the call, creates
  the LiveKit room if needed, and issues a LiveKit access token (a JWT). It
  also makes sure call memberships are cleaned up when a participant
  disappears.
- **LiveKit SFU.** A Selective Forwarding Unit: it receives each participant's
  media and forwards it to the others. It only lets in clients with a valid
  token.

### Why an application service?

An [application service](https://spec.matrix.org/latest/application-service-api/)
is a program that the homeserver trusts to act on its behalf. You register it
with the homeserver through a registration file. Synapse loads this file at
startup, and both sides use the tokens in it to authenticate each other. You
may know this mechanism from bridges.

lk-jwt-service uses it for three things:

1. **Receiving requests.** Clients don't call lk-jwt-service directly. They
   call their homeserver, which forwards the LiveKit endpoints to the service
   ([MSC4512](https://github.com/matrix-org/matrix-spec-proposals/pull/4512)).
2. **Checking membership.** Before issuing a token, the service asks the
   homeserver whether the user is in the room, without joining any room
   itself ([MSC4502](https://github.com/matrix-org/matrix-spec-proposals/pull/4502)).
3. **Acting for your users.** It can restart and send a user's delayed leave
   event, which only that user (or an application service acting for them)
   may do.

Unlike a bridge, lk-jwt-service doesn't receive any room events (`url: null`
in the registration) and doesn't create users.

## Joining a call

```mermaid
sequenceDiagram
    participant C as Client
    participant H as Your homeserver
    participant J as lk-jwt-service
    participant S as LiveKit SFU

    C->>H: GET /_matrix/client/v1/rtc/transports
    H-->>C: m.livekit transport with the SFU url
    C->>H: POST /_matrix/client/v1/rtc/livekit/get_token
    H->>J: forwarded (application service)
    J->>H: is the user joined to the room?
    H-->>J: yes
    J->>S: create LiveKit room (if missing)
    J-->>H: token
    H-->>C: token
    C->>S: connect with token, publish and subscribe media
```

1. The client asks its homeserver which transports it offers. The homeserver
   answers with what you configured in `matrix_rtc.transports`: for LiveKit,
   the SFU's WebSocket URL.
2. The client requests a token through the homeserver, naming the room, the
   call and the SFU URL.
3. lk-jwt-service checks that the URL is its own SFU, that the user is in the
   room, creates the LiveKit room if needed and returns a token.
4. The client connects to the SFU directly. Call media never passes through
   the homeserver or lk-jwt-service.

Only lk-jwt-service creates LiveKit rooms. That's why the SFU must have
`auto_create` disabled: otherwise anyone holding a token could create rooms.

## Joining a call on another homeserver's SFU

Each participant normally publishes on their own homeserver's SFU. To watch
and listen to others, a client connects to *their* SFUs as well. It learns
about them from the other participants' call membership events, and asks its
own homeserver for a token for each one:

```mermaid
sequenceDiagram
    participant C as Client (on your homeserver)
    participant H as Your homeserver
    participant J as Your lk-jwt-service
    participant RH as Remote homeserver
    participant RJ as Remote lk-jwt-service
    participant RS as Remote SFU

    C->>H: POST /rtc/livekit/get_token (server_name: remote)
    H->>J: forwarded
    J->>H: relay over federation
    H->>RH: POST /_matrix/federation/v1/rtc/livekit/get_token
    RH->>RJ: forwarded
    RJ->>RH: are the remote homeserver and the user in the room?
    RJ-->>C: token (back along the same path)
    C->>RS: connect
```

The remote lk-jwt-service checks room membership, so it only issues tokens to
users who share a room with its homeserver.

### Joining calls when your homeserver has no MatrixRTC backend

The same federation path makes a fallback possible. [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/blob/main/proposals/4195-matrixrtc-livekit.md)
lets clients use a remote SFU found in another participant's membership event
for **publishing** too, so a call works as long as at least one participant's
homeserver provides an SFU. A user whose homeserver has no SFU of its own then
gets their token from the remote homeserver, relayed over federation, and
publishes on that SFU.

- **Join, not start.** The SFU is found through a participant who is already
  in the call, so somebody with an SFU must be there first.
- **No delegated leave.** Delayed leave events are only managed for the SFU
  homeserver's own users.
- **The SFU operator decides.** The MSC says servers **SHOULD** let remote
  users publish and **MAY** restrict this. lk-jwt-service follows the SHOULD:
  `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS` defaults to `*`. Operators can
  narrow it to a list of homeservers or disable it; users of other homeservers
  then only get a token for watching and listening. See
  [Remote publishing](security.md#remote-publishing).
- **The relaying homeserver must support it** without running lk-jwt-service
  itself. For Synapse, this is still pending in
  [synapse#20569](https://github.com/element-hq/synapse/pull/20569).

This is a best-effort fallback, not a substitute for your own deployment.
Whether it works depends on the remote operator's policy. For how clients
pick SFUs, see the
[Element Call documentation](https://github.com/element-hq/element-call/tree/main/docs).

## Leaving a call: delegated leave events

Each participant announces that they're in a call with a membership event in
the room. When a client disappears without saying goodbye (lost connection,
crash, closed laptop), that membership would stay forever. To prevent this,
the client schedules a **delayed leave event** with its homeserver
([MSC4140](https://github.com/matrix-org/matrix-spec-proposals/pull/4140)):
an event that the homeserver sends automatically unless it keeps being
postponed.

The client then hands responsibility for it to lk-jwt-service:

```mermaid
sequenceDiagram
    participant C as Client
    participant H as Your homeserver
    participant J as lk-jwt-service
    participant S as LiveKit SFU

    C->>H: schedule delayed leave event
    C->>H: POST /rtc/livekit/delegate_delayed_leave
    H->>J: forwarded
    loop while connected
        J->>H: restart the delayed event
    end
    S->>J: webhook: participant left
    J->>H: send the delayed event now
    H-->>H: membership ends in the room
```

While the participant is connected to the SFU, lk-jwt-service keeps
postponing the event. When the SFU reports through its webhook that the
participant has left, the service sends the event immediately, and everyone
in the room sees that the participant has left.

This needs two things:

- The SFU's **webhook** must reach lk-jwt-service. Without it, the service
  doesn't notice disconnects. `LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS` makes the
  service poll the SFU as a fallback.
- The homeserver must allow delayed events (`max_event_delay_duration` in
  Synapse).

### Several homeservers sharing one SFU

An application service belongs to one homeserver, so each homeserver needs
its own lk-jwt-service. They can share a LiveKit SFU, but the SFU sends its
webhook to only one of them. The others don't learn about disconnects, so
their users' leave events are sent late. They can only fall back to polling
the SFU (`LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS`).

## Where this fits in the MatrixRTC rollout

The MatrixRTC proposals have been accepted, and clients are moving from their
unstable implementations to the final ones. Two things change on the way:

- **How clients announce that they're in a call.** Today this uses room state
  events. Matrix 2.0 moves to sticky events
  ([MSC4354](https://github.com/matrix-org/matrix-spec-proposals/pull/4354)).
  This is a change between clients; your deployment stays the same, and
  lk-jwt-service supports both.
- **How clients get tokens.** Older clients call lk-jwt-service directly
  (`livekit_service_url`). Current clients go through the homeserver, as
  described above. Which path a client takes depends on the transports you
  advertise, which is why the recommended configuration lists both for now.
  See [Supporting older clients](deployment.md#supporting-older-clients).

## Glossary

| Term | Meaning |
|---|---|
| **SFU** | Selective Forwarding Unit: a media server that forwards each participant's audio and video to the others. Here: LiveKit. |
| **Transport** | An entry in `matrix_rtc.transports` telling clients which SFU to use and how. `m.livekit` is the current type; `livekit` is the deprecated one older clients understand. |
| **Application service** | A program registered with a homeserver that may act on its behalf. |
| **Slot** | A call in a room (e.g. `m.call#room`). Each slot maps to one LiveKit room on the SFU. |
| **Local user** | A user of the homeserver lk-jwt-service is registered with. Local users may always publish and can have their delayed leave events managed. |
| **Remote user** | A user of another homeserver whose token request is relayed over federation. |
| **Delayed event** | An event the homeserver sends automatically after a timeout unless it's postponed (MSC4140). |
| **Delegated leave** | lk-jwt-service managing a participant's delayed leave event based on what the SFU reports. |
| **Standalone mode** | The deprecated way of running lk-jwt-service as a public service that clients call directly, not as an application service. See [Migrating from standalone mode](migrating-from-standalone.md). |
