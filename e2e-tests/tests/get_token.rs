// Copyright 2026 Element Creations Ltd.
//
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Element-Commercial
// Please see LICENSE files in the repository root for full details.

use lk_jwt_service_e2e_tests::{
    LIVEKIT_A_SFU_ADDR, LIVEKIT_A_URL, LIVEKIT_B_SFU_ADDR, LIVEKIT_B_URL, LiveKitParticipant,
    M_CALL_ROOM_SLOT_ID, M_CALL_ROOM_SLOT_ID_UNSTABLE, MatrixUser, SYNAPSE_A_CS_API_URL,
    SYNAPSE_A_SERVER_NAME, SYNAPSE_B_CS_API_URL, SYNAPSE_B_SERVER_NAME, SYNAPSE_C_CS_API_URL,
    assert_stack_is_up, attempt_publish_track, create_and_join_room,
    create_and_join_room_with_guest_access, get_livekit_token, join_room_via, register_guest,
    register_user, verify_livekit_token_is_usable,
};

/// Low-level POST to `/rtc/livekit/get_token` through `cs_api_url` as `user`,
/// optionally naming `server_name` as the SFU-hosting homeserver to relay
/// through via the MSC4512 federation proxy — the way a federated
/// participant does. Returns the raw status and JSON body without asserting
/// on success, so callers can check either an issued token or an expected
/// error.
async fn request_get_token(
    cs_api_url: &str,
    user: &MatrixUser,
    server_name: Option<&str>,
    livekit_url: &str,
    room_id: &str,
    slot_id: &str,
    member_id: &str,
) -> (reqwest::StatusCode, serde_json::Value) {
    let mut json = serde_json::json!({
        "room_id": room_id,
        "slot_id": slot_id,
        "url": livekit_url,
        "member_id": member_id,
    });
    if let Some(server_name) = server_name {
        json["server_name"] = server_name.into();
    }

    let resp = reqwest::Client::new()
        .post(format!(
            "{cs_api_url}/_matrix/client/v1/rtc/livekit/get_token"
        ))
        .bearer_auth(&user.access_token)
        .json(&json)
        .send()
        .await
        .expect("request to /rtc/livekit/get_token failed");
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.expect("response was not valid JSON");
    (status, body)
}

/// Like [`request_get_token`], but names `target_server_name` as the
/// SFU-hosting homeserver and asserts that the request succeeds, returning
/// the issued JWT.
async fn get_relayed_livekit_token(
    cs_api_url: &str,
    user: &MatrixUser,
    target_server_name: &str,
    livekit_url: &str,
    room_id: &str,
    slot_id: &str,
    member_id: &str,
) -> String {
    let (status, body) = request_get_token(
        cs_api_url,
        user,
        Some(target_server_name),
        livekit_url,
        room_id,
        slot_id,
        member_id,
    )
    .await;
    assert!(
        status.is_success(),
        "expected a successful get_token response, got {status}: {body}"
    );
    body["jwt"]
        .as_str()
        .unwrap_or_else(|| panic!("get_token response is missing `jwt`: {body}"))
        .to_owned()
}

/// A joined user succeeds in getting a token for the local SFU.
#[tokio::test]
async fn get_token_local_sfu_succeeds() {
    assert_stack_is_up();

    // Register a user and have them create (and thus join) a room.
    let user = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_A_CS_API_URL, &user).await;

    // Request a LiveKit token for that room through Synapse's C-S API. Synapse
    // proxies the request to its lk-jwt-service running as an application
    // service.
    let jwt = get_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &user,
        LIVEKIT_A_URL,
        &room_id,
        "m.call#ROOM",
        "e2e-member",
    )
    .await;

    // The proof that matters: a real LiveKit SFU actually accepts the
    // issued token and admits the participant into the room.
    verify_livekit_token_is_usable(LIVEKIT_A_SFU_ADDR, &jwt).await;
}

/// A joined local guest succeeds in getting a token for the local SFU, with
/// the same access as a regular user.
#[tokio::test]
async fn get_token_local_sfu_succeeds_for_guest() {
    assert_stack_is_up();

    // Alice creates (and thus joins) a room guests may join, and a guest
    // joins it.
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room_with_guest_access(SYNAPSE_A_CS_API_URL, &alice).await;
    let guest = register_guest(SYNAPSE_A_CS_API_URL).await;
    join_room_via(
        SYNAPSE_A_CS_API_URL,
        &guest,
        &room_id,
        SYNAPSE_A_SERVER_NAME,
    )
    .await;

    // The guest requests a LiveKit token through Synapse's C-S API, which
    // proxies guest requests under `rtc/livekit` to its lk-jwt-service
    // running as an application service, too.
    let jwt = get_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &guest,
        LIVEKIT_A_URL,
        &room_id,
        "m.call#ROOM",
        "e2e-member-guest",
    )
    .await;

    // The proof that matters: a real LiveKit SFU actually accepts the
    // issued token and lets the guest publish into the room.
    assert!(
        attempt_publish_track(LIVEKIT_A_SFU_ADDR, &jwt).await,
        "expected the guest's local token to be usable for publishing"
    );
}

/// A joined user succeeds in getting a token for a remote SFU.
#[tokio::test]
async fn get_token_remote_sfu_succeeds() {
    assert_stack_is_up();

    // Alice creates (and thus joins) a room on her own homeserver (hs A).
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_A_CS_API_URL, &alice).await;

    // Alice requests a token locally first, as the real MSC4195 flow expects:
    // this is what actually creates the LiveKit room (room.auto_create is
    // disabled), which the relayed request below never does on its own.
    get_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &alice,
        LIVEKIT_A_URL,
        &room_id,
        "m.call#ROOM",
        "e2e-member-alice",
    )
    .await;

    // Bob, on a different, federated homeserver (hs B), joins the same room.
    let bob = register_user(SYNAPSE_B_CS_API_URL, "bob", "e2e-test-password").await;
    join_room_via(SYNAPSE_B_CS_API_URL, &bob, &room_id, SYNAPSE_A_SERVER_NAME).await;

    // Bob requests a token through his own homeserver's C-S API, naming hs A
    // as the MatrixRTC session's SFU-hosting homeserver. hs B relays this to
    // hs A via the MSC4512 federation proxy, which in turn calls the S-S
    // endpoint on hs A's app service.
    let jwt = get_relayed_livekit_token(
        SYNAPSE_B_CS_API_URL,
        &bob,
        SYNAPSE_A_SERVER_NAME,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID_UNSTABLE,
        "e2e-member",
    )
    .await;

    // The proof that matters: hs A's real LiveKit SFU actually accepts the
    // issued token, even though it was requested through hs B.
    verify_livekit_token_is_usable(LIVEKIT_A_SFU_ADDR, &jwt).await;
}

/// A remote user's token only grants subscribe rights when the SFU's service
/// has remote publishing switched off, which is the default that stack A
/// runs with.
#[tokio::test]
async fn get_token_remote_sfu_cannot_publish() {
    assert_stack_is_up();

    // Alice creates (and thus joins) a room on her own homeserver (hs A) and
    // requests a token locally first, as the real MSC4195 flow expects: this
    // is what actually creates the LiveKit room (room.auto_create is
    // disabled), which the relayed request below never does on its own.
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_A_CS_API_URL, &alice).await;
    let alice_jwt = get_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &alice,
        LIVEKIT_A_URL,
        &room_id,
        "m.call#ROOM",
        "e2e-member-alice",
    )
    .await;

    // Bob, on a different, federated homeserver (hs B), joins the same room
    // and requests a token through his own homeserver's C-S API, naming hs A
    // as the MatrixRTC session's SFU-hosting homeserver. hs B relays this to
    // hs A via the MSC4512 federation proxy, which in turn calls the S-S
    // endpoint on hs A's app service, which has remote publishing switched
    // off.
    let bob = register_user(SYNAPSE_B_CS_API_URL, "bob", "e2e-test-password").await;
    join_room_via(SYNAPSE_B_CS_API_URL, &bob, &room_id, SYNAPSE_A_SERVER_NAME).await;
    let bob_jwt = get_relayed_livekit_token(
        SYNAPSE_B_CS_API_URL,
        &bob,
        SYNAPSE_A_SERVER_NAME,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID_UNSTABLE,
        "e2e-member-bob",
    )
    .await;

    // The proof that matters: the real LiveKit SFU actually enforces the
    // difference. As a positive control, Alice's local token can publish...
    assert!(
        attempt_publish_track(LIVEKIT_A_SFU_ADDR, &alice_jwt).await,
        "expected alice's local token to be usable for publishing"
    );
    // ...while Bob's remote token, issued for the exact same room, cannot.
    assert!(
        !attempt_publish_track(LIVEKIT_A_SFU_ADDR, &bob_jwt).await,
        "expected bob's remote token to be rejected for publishing"
    );
}

/// A remote user's token grants publish rights when the SFU's service has
/// remote publishing switched on, as stack B's has.
#[tokio::test]
async fn get_token_remote_sfu_can_publish_when_allowed() {
    assert_stack_is_up();

    // Bob creates (and thus joins) a room on his own homeserver (hs B) and
    // requests a token locally first, which creates the LiveKit room on hs
    // B's SFU.
    let bob = register_user(SYNAPSE_B_CS_API_URL, "bob", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_B_CS_API_URL, &bob).await;
    get_livekit_token(
        SYNAPSE_B_CS_API_URL,
        &bob,
        LIVEKIT_B_URL,
        &room_id,
        "m.call#ROOM",
        "e2e-member-bob",
    )
    .await;

    // Alice, on hs A, joins the room and requests a token for hs B's SFU
    // through her own homeserver, which relays it to hs B's app service.
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    join_room_via(
        SYNAPSE_A_CS_API_URL,
        &alice,
        &room_id,
        SYNAPSE_B_SERVER_NAME,
    )
    .await;
    let alice_jwt = get_relayed_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &alice,
        SYNAPSE_B_SERVER_NAME,
        LIVEKIT_B_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID_UNSTABLE,
        "e2e-member-alice",
    )
    .await;

    // The proof that matters: hs B's real LiveKit SFU lets Alice publish on
    // a token requested through hs A.
    assert!(
        attempt_publish_track(LIVEKIT_B_SFU_ADDR, &alice_jwt).await,
        "expected alice's remote token to be usable for publishing"
    );
}

/// A non-joined user is rejected.
#[tokio::test]
async fn get_token_rejects_non_member() {
    assert_stack_is_up();

    // Alice creates (and thus joins) a room; Bob never joins it.
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_A_CS_API_URL, &alice).await;
    let bob = register_user(SYNAPSE_A_CS_API_URL, "bob", "e2e-test-password").await;

    let (status, body) = request_get_token(
        SYNAPSE_A_CS_API_URL,
        &bob,
        None,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID_UNSTABLE,
        "e2e-member",
    )
    .await;

    assert_eq!(
        status.as_u16(),
        403,
        "expected 403 for a non-member, got {status}: {body}"
    );
    assert_eq!(body["errcode"].as_str(), Some("M_FORBIDDEN"));
}

/// A non-joined guest is rejected.
#[tokio::test]
async fn get_token_rejects_non_member_guest() {
    assert_stack_is_up();

    // Alice creates (and thus joins) a room guests may join; the guest never
    // joins it.
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room_with_guest_access(SYNAPSE_A_CS_API_URL, &alice).await;
    let guest = register_guest(SYNAPSE_A_CS_API_URL).await;

    let (status, body) = request_get_token(
        SYNAPSE_A_CS_API_URL,
        &guest,
        None,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID,
        "e2e-member-guest",
    )
    .await;

    assert_eq!(
        status.as_u16(),
        403,
        "expected 403 for a non-member guest, got {status}: {body}"
    );
    assert_eq!(body["errcode"].as_str(), Some("M_FORBIDDEN"));
}

/// A joined user is rejected if the remote server isn't joined.
#[tokio::test]
async fn get_token_rejects_when_remote_server_is_not_joined() {
    assert_stack_is_up();

    // Bob creates (and thus joins) a room on hs B. hs A never joins it.
    let bob = register_user(SYNAPSE_B_CS_API_URL, "bob", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_B_CS_API_URL, &bob).await;

    // Bob requests a token naming hs A as the SFU-hosting homeserver, even
    // though hs A has never seen this room.
    let (status, body) = request_get_token(
        SYNAPSE_B_CS_API_URL,
        &bob,
        Some(SYNAPSE_A_SERVER_NAME),
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID_UNSTABLE,
        "e2e-member",
    )
    .await;

    assert_eq!(
        status.as_u16(),
        403,
        "expected the local homeserver to reject the request, got {status}: {body}"
    );
    assert_eq!(body["errcode"].as_str(), Some("M_FORBIDDEN"));
}

/// The stable and unstable slot ID for room-wide `m.call` apps admit to the same LiveKit room
/// for two local users.
#[tokio::test]
async fn get_token_m_call_room_slot_stable_and_unstable_share_a_room() {
    assert_stack_is_up();

    // Alice creates (and thus joins) a room, Bob joins it too, both on hs A.
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_A_CS_API_URL, &alice).await;
    let bob = register_user(SYNAPSE_A_CS_API_URL, "bob", "e2e-test-password").await;
    join_room_via(SYNAPSE_A_CS_API_URL, &bob, &room_id, SYNAPSE_A_SERVER_NAME).await;

    // Alice is on a client that already uses the MSC4196 spelling, Bob on one
    // that still uses the legacy spelling.
    let alice_jwt = get_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &alice,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID,
        "e2e-member-alice",
    )
    .await;
    let bob_jwt = get_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &bob,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID_UNSTABLE,
        "e2e-member-bob",
    )
    .await;

    // Both users land in the same room. Bob, joining second, sees Alice already there.
    let alice_participant = LiveKitParticipant::connect(LIVEKIT_A_SFU_ADDR, &alice_jwt).await;
    let bob_participant = LiveKitParticipant::connect(LIVEKIT_A_SFU_ADDR, &bob_jwt).await;
    assert_eq!(
        bob_participant.join_info.room_name, alice_participant.join_info.room_name,
        "expected both spellings to map to the same LiveKit room"
    );
    assert!(
        bob_participant
            .join_info
            .other_participant_identities
            .contains(&alice_participant.join_info.identity),
        "expected bob to find alice in the room, got {:?}",
        bob_participant.join_info.other_participant_identities
    );
    bob_participant.disconnect().await;
    alice_participant.disconnect().await;
}

/// The stable and unstable slot ID for room-wide `m.call` apps admit to the same LiveKit room
/// for two users on different servers.
#[tokio::test]
async fn get_token_remote_sfu_m_call_room_slot_stable_and_unstable_share_a_room() {
    assert_stack_is_up();

    // Alice creates (and thus joins) a room on hs A and requests a token
    // locally first, which creates the LiveKit room on hs A's SFU. Her
    // client still uses the unstable slot ID.
    let alice = register_user(SYNAPSE_A_CS_API_URL, "alice", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_A_CS_API_URL, &alice).await;
    let alice_jwt = get_livekit_token(
        SYNAPSE_A_CS_API_URL,
        &alice,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID_UNSTABLE,
        "e2e-member-alice",
    )
    .await;

    // Bob, on hs B, joins the room and requests a token for hs A's SFU
    // through his own homeserver, using the stable slot ID. hs B relays
    // the request to hs A's service via the federation proxy.
    let bob = register_user(SYNAPSE_B_CS_API_URL, "bob", "e2e-test-password").await;
    join_room_via(SYNAPSE_B_CS_API_URL, &bob, &room_id, SYNAPSE_A_SERVER_NAME).await;
    let bob_jwt = get_relayed_livekit_token(
        SYNAPSE_B_CS_API_URL,
        &bob,
        SYNAPSE_A_SERVER_NAME,
        LIVEKIT_A_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID,
        "e2e-member-bob",
    )
    .await;

    // Both users land in the same room. Bob, joining second, sees Alice already there.
    let alice_participant = LiveKitParticipant::connect(LIVEKIT_A_SFU_ADDR, &alice_jwt).await;
    let bob_participant = LiveKitParticipant::connect(LIVEKIT_A_SFU_ADDR, &bob_jwt).await;
    assert_eq!(
        bob_participant.join_info.room_name, alice_participant.join_info.room_name,
        "expected both spellings to map to the same LiveKit room"
    );
    assert!(
        bob_participant
            .join_info
            .other_participant_identities
            .contains(&alice_participant.join_info.identity),
        "expected bob to find alice in the room, got {:?}",
        bob_participant.join_info.other_participant_identities
    );
    bob_participant.disconnect().await;
    alice_participant.disconnect().await;
}

/// Two services fronting the same SFU keep their token bearers in separate
/// LiveKit rooms, even for the same Matrix room and slot. A client that holds
/// a token from each service for the same SFU URL and LiveKit identity can
/// thus use both without one connection terminating the other
/// (adr/2-per-server-rooms.md). Stacks B and C share stack B's SFU.
#[tokio::test]
async fn get_token_services_sharing_an_sfu_use_separate_rooms() {
    assert_stack_is_up();

    // Bob creates (and thus joins) a room on hs B, requests a token from hs
    // B's service and connects to the shared SFU.
    let bob = register_user(SYNAPSE_B_CS_API_URL, "bob", "e2e-test-password").await;
    let room_id = create_and_join_room(SYNAPSE_B_CS_API_URL, &bob).await;
    let bob_jwt = get_livekit_token(
        SYNAPSE_B_CS_API_URL,
        &bob,
        LIVEKIT_B_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID,
        "e2e-member-bob",
    )
    .await;
    let bob_participant = LiveKitParticipant::connect(LIVEKIT_B_SFU_ADDR, &bob_jwt).await;

    // Carol, on hs C, joins the same Matrix room and requests a token for
    // the very same SFU URL and slot from her own homeserver's service.
    let carol = register_user(SYNAPSE_C_CS_API_URL, "carol", "e2e-test-password").await;
    join_room_via(
        SYNAPSE_C_CS_API_URL,
        &carol,
        &room_id,
        SYNAPSE_B_SERVER_NAME,
    )
    .await;
    let carol_local_jwt = get_livekit_token(
        SYNAPSE_C_CS_API_URL,
        &carol,
        LIVEKIT_B_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID,
        "e2e-member-carol",
    )
    .await;
    let carol_local_participant =
        LiveKitParticipant::connect(LIVEKIT_B_SFU_ADDR, &carol_local_jwt).await;

    // hs C's service put Carol into a LiveKit room of its own.
    assert_ne!(
        carol_local_participant.join_info.room_name, bob_participant.join_info.room_name,
        "expected the two services to use different LiveKit rooms on the shared SFU"
    );
    assert!(
        !carol_local_participant
            .join_info
            .other_participant_identities
            .contains(&bob_participant.join_info.identity),
        "expected carol not to meet bob in hs C's LiveKit room, got {:?}",
        carol_local_participant
            .join_info
            .other_participant_identities
    );

    // Carol additionally requests a token from hs B's service, relayed
    // through her own homeserver, with the same member ID and thus the same
    // LiveKit identity. This one leads to the room Bob is in.
    let carol_relayed_jwt = get_relayed_livekit_token(
        SYNAPSE_C_CS_API_URL,
        &carol,
        SYNAPSE_B_SERVER_NAME,
        LIVEKIT_B_URL,
        &room_id,
        M_CALL_ROOM_SLOT_ID,
        "e2e-member-carol",
    )
    .await;
    let carol_relayed_participant =
        LiveKitParticipant::connect(LIVEKIT_B_SFU_ADDR, &carol_relayed_jwt).await;
    assert_eq!(
        carol_relayed_participant.join_info.identity, carol_local_participant.join_info.identity,
        "expected both services to derive the same LiveKit identity for carol"
    );
    assert_eq!(
        carol_relayed_participant.join_info.room_name, bob_participant.join_info.room_name,
        "expected hs B's service to put carol into the same LiveKit room as bob"
    );
    assert!(
        carol_relayed_participant
            .join_info
            .other_participant_identities
            .contains(&bob_participant.join_info.identity),
        "expected carol to meet bob in hs B's LiveKit room, got {:?}",
        carol_relayed_participant
            .join_info
            .other_participant_identities
    );

    carol_relayed_participant.disconnect().await;
    carol_local_participant.disconnect().await;
    bob_participant.disconnect().await;
}
