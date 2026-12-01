// Copyright 2026 Element Creations Ltd.
//
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Element-Commercial
// Please see LICENSE files in the repository root for full details.

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::fake_homeserver::FakeHomeserver;
use crate::fake_redis::FakeRedis;
use crate::harness::{LIVEKIT_KEY, LIVEKIT_SECRET, Service};

const REDIS_JOBS_HASH_KEY: &str = "lk-jwt:jobs";

/// Decode a LiveKit JWT issued with the service's API secret and return
/// its claims.
#[track_caller]
pub fn decode_livekit_jwt(jwt: &str) -> Value {
    let key = DecodingKey::from_secret(LIVEKIT_SECRET.as_bytes()).expect("invalid HMAC secret");
    let validation = Validation::new(Algorithm::HS256);
    let data = jsonwebtoken::decode::<Value>(jwt, &key, &validation)
        .unwrap_or_else(|e| panic!("failed to decode LiveKit JWT: {e} (jwt: {jwt})"));
    data.claims
}

/// Assert status and errcode of a Matrix error response.
#[track_caller]
pub fn expect_matrix_error(status: u16, body: &str, want_status: u16, want_errcode: &str) {
    assert_eq!(
        status, want_status,
        "unexpected status (expected {want_status}, got {status}, body: {body})"
    );
    let error: Value = serde_json::from_str(body)
        .unwrap_or_else(|e| panic!("response body is not JSON: {e} (body: {body})"));
    let errcode = error["errcode"].as_str();
    let errcode_str = errcode.unwrap_or("None");
    assert_eq!(
        errcode,
        Some(want_errcode),
        "unexpected errcode (expected: {want_errcode}, got: {errcode_str}, body: {body})"
    );
}

/// Assert that no /openid/userinfo lookups were made.
#[track_caller]
pub fn expect_no_user_info_lookups(hs: &FakeHomeserver) {
    assert!(
        hs.user_info_requests().is_empty(),
        "expected no user info lookups, got {:?}",
        hs.user_info_requests()
    );
}

/// Assert that exactly one /openid/userinfo lookup was made, carrying the
/// given access token.
#[track_caller]
pub fn expect_user_info_lookup(hs: &FakeHomeserver, access_token: &str) {
    let requests = hs.user_info_requests();
    assert_eq!(
        requests.len(),
        1,
        "expected exactly one user info lookup, got {:?}",
        requests
    );
    assert_eq!(requests[0].access_token, access_token);
}

/// Assert that no /delayed_events request has been recorded.
#[track_caller]
pub fn expect_no_delayed_event_requests(hs: &FakeHomeserver) {
    let requests = hs.delayed_event_requests();
    assert!(
        requests.is_empty(),
        "expected no delayed event actions, got {:?}",
        requests
    );
}

/// Assert that no /delayed_events request with the given delay ID and
/// action has been recorded.
#[track_caller]
pub fn expect_no_delayed_event_request(hs: &FakeHomeserver, delay_id: &str, action: &str) {
    let requests = hs.delayed_event_requests();
    assert!(
        !requests
            .iter()
            .any(|r| r.delay_id == delay_id && r.action == action),
        "expected no {action:?} request with delay_id {delay_id:?}, got {requests:?}"
    );
}

/// Assert that a /delayed_events request with the given delay ID and action
/// has been recorded.
#[track_caller]
pub fn expect_delayed_event_request(hs: &FakeHomeserver, delay_id: &str, action: &str) {
    let requests = hs.delayed_event_requests();
    assert!(
        requests
            .iter()
            .any(|r| r.delay_id == delay_id && r.action == action),
        "expected a {action:?} request with delay_id {delay_id:?}, got {requests:?}"
    );
}

/// Poll until a /delayed_events request with the given delay ID and action
/// has been recorded, or panic once the timeout elapses.
pub async fn wait_for_delayed_event_request(
    hs: &FakeHomeserver,
    delay_id: &str,
    action: &str,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    loop {
        let requests = hs.delayed_event_requests();
        if requests
            .iter()
            .any(|r| r.delay_id == delay_id && r.action == action)
        {
            return;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for a {action:?} request with delay_id {delay_id:?}, got {requests:?}"
            );
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Assert that exactly `count` /delayed_events requests with the given
/// delay ID and action have been recorded.
#[track_caller]
pub fn expect_delayed_event_request_count(
    hs: &FakeHomeserver,
    delay_id: &str,
    action: &str,
    count: usize,
) {
    let requests = hs.delayed_event_requests();
    let matching = requests
        .iter()
        .filter(|r| r.delay_id == delay_id && r.action == action)
        .count();
    assert_eq!(
        matching, count,
        "expected {count} {action:?} request(s) with delay_id {delay_id:?}, got {matching} (all requests: {requests:?})"
    );
}

/// Assert that a /delayed_events request with the given delay ID and action
/// has been recorded, authenticated via application-service identity
/// assertion as `as_token` / `user_id`.
#[track_caller]
pub fn expect_delayed_event_request_identity(
    hs: &FakeHomeserver,
    delay_id: &str,
    action: &str,
    as_token: &str,
    user_id: &str,
) {
    let requests = hs.delayed_event_requests();
    assert!(
        requests.iter().any(|r| {
            r.delay_id == delay_id
                && r.action == action
                && r.authorization == format!("Bearer {as_token}")
                && r.user_id == user_id
        }),
        "expected a {action:?} request with delay_id {delay_id:?} authenticated as \
         {user_id:?} via as_token {as_token:?}, got {requests:?}"
    );
}

/// Poll until at least `count` /delayed_events requests with the given
/// delay ID and action have been recorded, or panic once the timeout
/// elapses.
pub async fn wait_for_delayed_event_request_count(
    hs: &FakeHomeserver,
    delay_id: &str,
    action: &str,
    count: usize,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    loop {
        let requests = hs.delayed_event_requests();
        let matching = requests
            .iter()
            .filter(|r| r.delay_id == delay_id && r.action == action)
            .count();
        if matching >= count {
            return;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for {count} {action:?} request(s) with delay_id {delay_id:?}, got {matching} (all requests: {requests:?})"
            );
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The AS token that `app_service_env` configures.
pub const APP_SERVICE_AS_TOKEN: &str = "as_token";

/// Environment that makes the service the application service of the fake
/// homeserver `hs`, for `ServiceConfig::extra_env`.
pub fn app_service_env(hs: &FakeHomeserver) -> HashMap<String, String> {
    HashMap::from([
        (
            "LIVEKIT_AS_TOKEN".to_owned(),
            APP_SERVICE_AS_TOKEN.to_owned(),
        ),
        ("LIVEKIT_HS_TOKEN".to_owned(), "hs_token".to_owned()),
        (
            "LIVEKIT_HS_SERVER_NAME".to_owned(),
            hs.server_name().to_owned(),
        ),
    ])
}

/// Assert that no /is_joined request has been recorded.
#[track_caller]
pub fn expect_no_is_joined_requests(hs: &FakeHomeserver) {
    let requests = hs.is_joined_requests();
    assert!(
        requests.is_empty(),
        "expected no is_joined requests, got {:?}",
        requests
    );
}

/// Assert that an /is_joined request for the given room and mxid has been
/// recorded with the given `as_token` as its authorization.
#[track_caller]
pub fn expect_is_joined_request(hs: &FakeHomeserver, room_id: &str, mxid: &str, as_token: &str) {
    let requests = hs.is_joined_requests();
    assert!(
        requests.iter().any(|r| r.room_id == room_id
            && r.mxid == mxid
            && r.authorization == format!("Bearer {as_token}")),
        "expected an is_joined request for room {room_id:?}, mxid {mxid:?}, as_token {as_token:?}, got {requests:?}"
    );
}

/// Assert that no /is_joined request for the given room and mxid has been
/// recorded.
#[track_caller]
pub fn expect_no_is_joined_request(hs: &FakeHomeserver, room_id: &str, mxid: &str) {
    let requests = hs.is_joined_requests();
    assert!(
        !requests
            .iter()
            .any(|r| r.room_id == room_id && r.mxid == mxid),
        "expected an is_joined request for room {room_id:?}, mxid {mxid:?}, got {requests:?}"
    );
}

/// Assert that no fed_proxy request has been recorded.
#[track_caller]
pub fn expect_no_fed_proxy_requests(hs: &FakeHomeserver) {
    let requests = hs.fed_proxy_requests();
    assert!(
        requests.is_empty(),
        "expected no fed_proxy requests, got {:?}",
        requests
    );
}

/// The `/get_token` S-S path from MSC4195.
const GET_TOKEN_SS_PATH: &str = "/_matrix/federation/v1/rtc/livekit/get_token";

/// Assert that exactly one /fed_proxy request targeting `destination` has
/// been recorded with the specified parameters.
#[track_caller]
pub fn expect_fed_proxy_request(
    hs: &FakeHomeserver,
    destination: &str,
    as_token: &str,
    expected_body: &Value,
) {
    let requests = hs.fed_proxy_requests();
    assert_eq!(
        requests.len(),
        1,
        "expected exactly one fed_proxy request to destination {destination:?}, got {requests:?}"
    );
    let r = &requests[0];
    assert_eq!(
        r.destination, destination,
        "unexpected fed_proxy destination"
    );
    assert_eq!(r.method, "POST", "unexpected fed_proxy method");
    assert_eq!(
        r.authorization,
        format!("Bearer {as_token}"),
        "unexpected fed_proxy authorization"
    );
    assert_eq!(r.path, GET_TOKEN_SS_PATH, "unexpected fed_proxy S-S path");
    assert_eq!(
        r.body.as_ref(),
        Some(expected_body),
        "unexpected fed_proxy relayed body"
    );
}

/// The stable slot ID of room-wide `m.call` application instances.
pub const M_CALL_ROOM_SLOT_ID: &str = "m.call#room";

/// The unstable slot ID of room-wide `m.call` application instances used by
/// earlier implementations of MSC4196.
pub const M_CALL_ROOM_SLOT_ID_UNSTABLE: &str = "m.call#ROOM";

pub fn livekit_room_alias(matrix_room: &str, slot_id: &str) -> String {
    let marshalled =
        serde_json::to_vec(&[matrix_room, slot_id]).expect("string arrays always serialize");
    STANDARD_NO_PAD.encode(Sha256::digest(marshalled))
}

/// The LiveKit identity used by the legacy endpoints.
pub fn legacy_livekit_identity(matrix_id: &str, device_id: &str, member_id: &str) -> String {
    let marshalled = serde_json::to_vec(&[matrix_id, device_id, member_id])
        .expect("string arrays always serialize");
    STANDARD_NO_PAD.encode(Sha256::digest(marshalled))
}

/// The LiveKit identity used by the `/rtc/livekit` endpoints.
pub fn livekit_identity(matrix_id: &str, member_id: &str) -> String {
    let marshalled =
        serde_json::to_vec(&[matrix_id, member_id]).expect("string arrays always serialize");
    STANDARD_NO_PAD.encode(Sha256::digest(marshalled))
}

fn redis_job_field(room: &str, identity: &str) -> String {
    serde_json::to_string(&[room, identity]).expect("string arrays always serialize")
}

#[track_caller]
pub fn expect_job_persisted(redis: &FakeRedis, room: &str, identity: &str) {
    assert!(
        redis.hash_field_exists(REDIS_JOBS_HASH_KEY, &redis_job_field(room, identity)),
        "expected a persisted job for room {room:?}, identity {identity:?}"
    );
}

#[track_caller]
pub fn expect_job_not_persisted(redis: &FakeRedis, room: &str, identity: &str) {
    assert!(
        !redis.hash_field_exists(REDIS_JOBS_HASH_KEY, &redis_job_field(room, identity)),
        "expected no persisted job for room {room:?}, identity {identity:?}"
    );
}

pub async fn wait_for_job_removed(
    redis: &FakeRedis,
    room: &str,
    identity: &str,
    timeout: Duration,
) {
    let field = redis_job_field(room, identity);
    let deadline = Instant::now() + timeout;
    loop {
        if !redis.hash_field_exists(REDIS_JOBS_HASH_KEY, &field) {
            return;
        }
        if Instant::now() >= deadline {
            panic!(
                "timed out waiting for the job (room {room:?}, identity {identity:?}) to be removed from the store"
            );
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Send a signed LiveKit SFU webhook to the service's /sfu_webhook endpoint.
pub async fn send_sfu_webhook(
    svc: &Service,
    event: &str,
    room: &str,
    identity: &str,
    disconnect_reason: Option<&str>,
) {
    let mut participant = json!({ "identity": identity });
    if let Some(reason) = disconnect_reason {
        participant["disconnectReason"] = json!(reason);
    }
    let body = json!({
        "event": event,
        "room": {"name": room},
        "participant": participant,
        "id": "evt_integration_test",
        "createdAt": 0,
    })
    .to_string();

    let sha256_claim = STANDARD.encode(Sha256::digest(body.as_bytes()));
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let claims = json!({
        "iss": LIVEKIT_KEY,
        "iat": now,
        "nbf": now,
        "exp": now + 60,
        "sha256": sha256_claim,
    });
    let token = jsonwebtoken::encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(LIVEKIT_SECRET.as_bytes()).expect("invalid HMAC secret"),
    )
    .expect("failed to sign webhook token");

    let resp = reqwest::Client::new()
        .post(format!("{}/sfu_webhook", svc.base_url))
        .header("Authorization", &token)
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .await
        .expect("webhook request failed");
    assert_eq!(resp.status().as_u16(), 200, "webhook POST was not accepted");
}
