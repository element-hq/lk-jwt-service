// Copyright 2026 Element Creations Ltd.
//
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Element-Commercial
// Please see LICENSE files in the repository root for full details.

use lk_jwt_service_e2e_tests::{
    APPSERVICE_ID, AUTH_SERVICE_A_URL, AUTH_SERVICE_B_URL, AUTH_SERVICE_C_URL,
    SYNAPSE_A_SERVER_NAME, SYNAPSE_B_SERVER_NAME, SYNAPSE_C_SERVER_NAME, assert_stack_is_up,
};

/// Triggers the app-service ping roundtrip to ensure the service and the homeserver
/// can reach each other.
#[tokio::test]
async fn appservice_ping_round_trip_succeeds() {
    assert_stack_is_up();

    for (auth_service_url, server_name) in [
        (AUTH_SERVICE_A_URL, SYNAPSE_A_SERVER_NAME),
        (AUTH_SERVICE_B_URL, SYNAPSE_B_SERVER_NAME),
        (AUTH_SERVICE_C_URL, SYNAPSE_C_SERVER_NAME),
    ] {
        let resp = reqwest::Client::new()
            .post(format!("{auth_service_url}/appservice-ping"))
            .json(&serde_json::json!({
                "server_name": server_name,
                "appservice_id": APPSERVICE_ID,
            }))
            .send()
            .await
            .expect("request to /appservice-ping failed");

        let status = resp.status();
        let body: serde_json::Value = resp.json().await.expect("response was not valid JSON");
        assert!(
            status.is_success(),
            "{server_name}: expected a successful response, got {status}: {body}"
        );
        assert!(
            body.get("duration_ms").and_then(|v| v.as_u64()).is_some(),
            "{server_name}: expected a `duration_ms` field in the homeserver's response, got {body}"
        );
    }
}
