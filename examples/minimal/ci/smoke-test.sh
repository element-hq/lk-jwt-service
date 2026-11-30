#!/bin/sh
# Boots examples/minimal the way an operator would (setup.sh, then
# docker compose) and checks that the components work together.
#
# Usage: examples/minimal/ci/smoke-test.sh
#
# Environment:
#   LK_JWT_IMAGE  lk-jwt-service image to test instead of the one pinned in
#                 compose.yaml, e.g. one built from the current checkout.
#   WORKDIR       Where to run the example. Must be shareable with Docker
#                 (e.g. below your home directory with Colima).
#   KEEP=1        Leave the stack running afterwards.


# Functions below are called indirectly (trap, wait_for).
# shellcheck disable=SC2317

set -eu

EXAMPLE=$(cd "$(dirname "$0")/.." && pwd)
REPO=$(cd "$EXAMPLE/../.." && pwd)
WORKDIR=${WORKDIR:-$REPO/target/example-smoke}
MATRIX_DOMAIN=matrix.example.test
RTC_DOMAIN=matrix-rtc.example.test
PROJECT=lk-jwt-example-smoke
CURL_IMAGE=docker.io/curlimages/curl:8.11.1

rm -rf "$WORKDIR"
mkdir -p "$WORKDIR"
cp -R "$EXAMPLE/." "$WORKDIR/"
cd "$WORKDIR"
rm -rf .env config ci/caddy-root.crt

./setup.sh "$MATRIX_DOMAIN" "$RTC_DOMAIN" >/dev/null

FILES="-f compose.yaml -f ci/compose.ci.yaml"
if [ -n "${LK_JWT_IMAGE:-}" ]; then
    printf 'services:\n  lk-jwt-service:\n    image: %s\n' "$LK_JWT_IMAGE" > ci/compose.image.yaml
    FILES="$FILES -f ci/compose.image.yaml"
fi
# shellcheck disable=SC2086
dc() { docker compose -p "$PROJECT" $FILES "$@"; }

cleanup() {
    status=$?
    if [ "$status" -ne 0 ]; then
        echo "--- logs ---"
        dc logs --no-color --tail 50 || true
    fi
    if [ "${KEEP:-}" != 1 ]; then
        dc down -v >/dev/null 2>&1 || true
    fi
    exit "$status"
}
trap cleanup EXIT

wait_for() { # description, command...
    desc=$1; shift
    i=0
    until "$@" >/dev/null 2>&1; do
        i=$((i + 1))
        if [ $i -gt 60 ]; then echo "Timed out waiting for $desc" >&2; return 1; fi
        sleep 2
    done
}
healthy() { [ "$(docker inspect -f '{{.State.Health.Status}}' "$(dc ps -q "$1")")" = healthy ]; }

echo "Starting Caddy, Synapse and LiveKit"
dc up -d caddy synapse livekit
wait_for "Caddy's local CA" dc exec -T caddy test -f /data/caddy/pki/authorities/local/root.crt
dc exec -T caddy cat /data/caddy/pki/authorities/local/root.crt > ci/caddy-root.crt

echo "Starting lk-jwt-service"
dc up -d lk-jwt-service
wait_for "Synapse" healthy synapse
wait_for "lk-jwt-service" healthy lk-jwt-service

curl_() {
    docker run --rm --network "${PROJECT}_default" \
        -v "$WORKDIR/ci/caddy-root.crt:/ca.crt:ro" \
        "$CURL_IMAGE" -s --cacert /ca.crt "$@"
}
M=https://$MATRIX_DOMAIN
failed=0
check() { # description, got, want
    if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: got '$2', want '$3'"; failed=1; fi
}

for user in alice bob; do
    dc exec -T synapse register_new_matrix_user -u "$user" -p "password-$user" \
        --no-admin -c /config/homeserver.yaml http://localhost:8008 >/dev/null
done
login() {
    curl_ -X POST "$M/_matrix/client/v3/login" -H 'Content-Type: application/json' \
        -d "{\"type\":\"m.login.password\",\"identifier\":{\"type\":\"m.id.user\",\"user\":\"$1\"},\"password\":\"password-$1\"}" \
        | jq -r .access_token
}
ALICE=$(login alice)
BOB=$(login bob)
ROOM=$(curl_ -X POST "$M/_matrix/client/v3/createRoom" -H "Authorization: Bearer $ALICE" \
    -H 'Content-Type: application/json' -d '{}' | jq -r .room_id)

TRANSPORTS=$(curl_ "$M/_matrix/client/v1/rtc/transports" -H "Authorization: Bearer $ALICE")
check "transports: m.livekit url" \
    "$(echo "$TRANSPORTS" | jq -r '.transports[] | select(.type == "m.livekit") | .url')" \
    "wss://$RTC_DOMAIN"
check "transports: livekit livekit_service_url" \
    "$(echo "$TRANSPORTS" | jq -r '.transports[] | select(.type == "livekit") | .livekit_service_url')" \
    "https://$RTC_DOMAIN/livekit/jwt"

get_token() { # access token, url -> prints "<http status> <body>"
    curl_ -w ' %{http_code}' -X POST "$M/_matrix/client/v1/rtc/livekit/get_token" \
        -H "Authorization: Bearer $1" -H 'Content-Type: application/json' \
        -d "{\"room_id\":\"$ROOM\",\"slot_id\":\"m.call#room\",\"member_id\":\"m1\",\"url\":\"$2\"}"
}
RESP=$(get_token "$ALICE" "wss://$RTC_DOMAIN")
check "get_token: room member gets a token" "${RESP##* }" 200
check "get_token: token is a JWT" \
    "$(echo "${RESP% *}" | jq -r '.jwt | split(".") | length')" 3
RESP=$(get_token "$BOB" "wss://$RTC_DOMAIN")
check "get_token: non-member is refused" "${RESP##* }" 403
RESP=$(get_token "$ALICE" "wss://other.example.test")
check "get_token: wrong SFU url is refused" "${RESP##* }" 400

check "legacy route /livekit/jwt is served" \
    "$(curl_ -o /dev/null -w '%{http_code}' "https://$RTC_DOMAIN/livekit/jwt/healthz")" 200

exit $failed
