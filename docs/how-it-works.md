# How it works

This page explains how lk-jwt-service fits between Matrix clients, your
homeserver and a LiveKit SFU.

## The components

- **Matrix client.** Finds out which SFU to use, asks its homeserver for a
  token, and then sends and receives audio and video through the SFU.
- **Homeserver.** Advertises the SFU to its clients (`/rtc/transports`) and
  passes token requests on to lk-jwt-service. It doesn't need to know
  anything about LiveKit.
- **lk-jwt-service.** Checks that the requester may join the call, creates
  the LiveKit room if needed, and issues a LiveKit access token (a JWT). It
  also makes sure call memberships are cleaned up when a participant
  disappears.
- **LiveKit SFU.** A Selective Forwarding Unit. It receives each participant's
  media and forwards it to the others. It only grants access to clients with a valid
  token.

### Why an application service?

[Application services](https://spec.matrix.org/v1.19/application-service-api/)
extend a homeserver's functionality, independent of how the homeserver itself
is implemented. lk-jwt-service provides the LiveKit endpoints of MatrixRTC as
an application service, which allows them to be integrated into any homeserver
that supports the application service API and the extensions below. You register
the service with the homeserver through a [registration file](configuration.md#the-app-service-registration-file).

lk-jwt-service uses the application service API for these things:

1. **Receiving requests.** Clients don't call lk-jwt-service directly. They
   call their homeserver, which forwards the LiveKit endpoints of the
   Client-Server and Server-Server API to the service
   ([MSC4512](https://github.com/matrix-org/matrix-spec-proposals/pull/4512)).
1. **Making federation requests.** When local users request a token for
  a remote server's SFU, the service obtains it by calling the LiveKit token
  API on the remote server's Server-Server API.
1. **Checking membership.** Before issuing a token, the service asks the
   homeserver whether the user is in the room, without joining any room
   itself ([MSC4502](https://github.com/matrix-org/matrix-spec-proposals/pull/4502)).
1. **Acting for your users.** The service restarts and sends a user's delegated
   delayed leave event, which only that user (or a privileged application service
   acting for them) may do.

lk-jwt-service doesn't receive any room events (`url: null` in the
registration) and doesn't create users.

## Connecting to a local SFU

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
    J->>H: is the user joined to the Matrix room?
    H-->>J: yes
    J->>S: create LiveKit room (if missing)
    J-->>H: token
    H-->>C: token
    C->>S: connect with token, publish and subscribe media
```

1. The client asks its homeserver which transports it offers. The homeserver
   answers with what you configured in `matrix_rtc.transports`, most importantly
   the SFU's WebSocket URL.
2. The client requests a token through the homeserver, naming the room, the
   call and the SFU URL.
3. lk-jwt-service checks that the URL is its own SFU, that the user is in the
   room, creates the LiveKit room if needed and returns a token.
4. The client connects to the SFU directly. Call media never passes through
   the homeserver or lk-jwt-service.

## Connecting to a remote SFU

Each participant normally publishes on their own homeserver's SFU. To watch
and listen to others, a client connects to *their* SFUs as well. It learns
about them from the other participants' call membership events, and asks its
own homeserver for a token for each one.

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
    RJ->>RH: are the user and one of your users<br/>in the Matrix room?
    RJ-->>C: token (back along the same path)
    C->>RS: connect
```

The remote lk-jwt-service checks Matrix room membership and only
issues tokens to users who share the Matrix room with at least one of
its own homeserver's users.

### Joining calls when your homeserver has no MatrixRTC backend

The same federation path makes a fallback possible. [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/pull/4195)
lets clients use a remote SFU found in another participant's membership event
for **publishing** too, so a call works as long as at least one participant's
homeserver provides an SFU. A user whose homeserver has no SFU of its own then
gets their token from the remote homeserver, relayed over federation, and
publishes on that SFU.

- **Join, not start.** The remote SFU is only discovered through a participant who
  is already in the call. So somebody with an SFU must start the call first.
- **No delegated leave.** Delayed leave events are only managed for the
  local users of the homeserver owning the SFU.
- **The SFU operator decides.** By default, lk-jwt-service only
  lets remote users subscribe to media. Operators can allow publishing
  with `LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS`. See
  [Remote publishing](security.md#remote-publishing) for further
  details.
- **The homeserver without a MatrixRTC backend must pass token requests on over federation.**
  Synapse does this by itself from 1.167.0, without lk-jwt-service
  ([synapse#20569](https://github.com/element-hq/synapse/pull/20569)).

This is a best-effort fallback, not a substitute for your own deployment.
Whether it works depends on the remote operator's policy.

## Leaving a call: delegated leave events

Each participant announces that they're in a call with a membership event in
the room. When a client disappears without saying goodbye (lost connection,
crash, closed laptop), that membership would continue lingering. To prevent this,
the client schedules a **delayed leave event** with its homeserver
([MSC4140](https://github.com/matrix-org/matrix-spec-proposals/pull/4140)).
This is an event that the homeserver sends automatically unless it keeps being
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

For this to work, two things are required:

- The SFU's **webhook** must reach lk-jwt-service. Without this, the service
  doesn't notice participants disconnecting. `LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS`
  makes the service poll the SFU as a fallback.
- The homeserver must allow delayed events (`max_event_delay_duration` in
  Synapse's configuration).

### Several homeservers sharing one SFU

An application service belongs to one homeserver, so each homeserver needs
its own lk-jwt-service. They can share a single LiveKit SFU, however. LiveKit
sends its webhook to every URL in `webhook.urls`, but signs them all with a
single API key, so all services sharing the SFU must use that one key pair.

Each service uses its own LiveKit rooms on the shared SFU. The room name is
derived from the Matrix room, the slot and the service's `LIVEKIT_HS_SERVER_NAME`.
A call that uses several of these services therefore spans several LiveKit rooms,
just as if each service had its own SFU.

## Where this fits in the MatrixRTC rollout

The MatrixRTC proposals have been accepted, and clients are moving from their
unstable implementations to the final ones. Two things change on the way:

- **How clients announce that they're in a call.** Today this uses room state
  events. Matrix 2.0 moves to sticky events
  ([MSC4354](https://github.com/matrix-org/matrix-spec-proposals/pull/4354)).
  This is a change between clients. Your deployment stays the same, and
  lk-jwt-service supports both.
- **How clients get tokens.** Older clients call lk-jwt-service directly
  (`livekit_service_url`). Current clients go through the homeserver, as
  described above. Which path a client takes depends on the transports you
  advertise, which is why the recommended configuration lists both for now.
  See [Supporting older clients](deployment.md#supporting-older-clients) for
  more details.

## Glossary

| Term | Meaning |
|---|---|
| **SFU** | Selective Forwarding Unit: a media server that forwards each participant's audio and video to the others. LiveKit is an SFU. |
| **MatrixRTC transport** | How participants exchange media, e.g. through a LiveKit SFU. The homeserver advertises its transports on `/rtc/transports`, configured in Synapse's `matrix_rtc.transports` config setting. `m.livekit` is the stable type. `livekit` is the unstable type from earlier versions of [MSC4195](https://github.com/matrix-org/matrix-spec-proposals/pull/4195) that older clients still use. |
| **Application service** | A program registered with a homeserver that extends its functionality. |
| **MatrixRTC slot** | Where a MatrixRTC session takes place in a Matrix room, e.g. `m.call#room` for the room's call. Each slot maps to one LiveKit room on the SFU. |
| **Local user** | A user of the homeserver lk-jwt-service is registered with. Local users may always publish, and can have their delayed leave events managed. |
| **Remote user** | A user of another homeserver whose token request is relayed over federation. |
| **Delayed event** | An event the homeserver sends automatically after a timeout unless it's postponed (MSC4140). |
| **Delegated leave** | lk-jwt-service managing a participant's delayed leave event based on what the SFU reports. |
