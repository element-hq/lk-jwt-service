#!/bin/sh
# Renders ./config from ./templates and generates secrets into .env and the
# application service registration.
#
# Usage: ./setup.sh <matrix-domain> <rtc-domain>
#   e.g. ./setup.sh matrix.example.org matrix-rtc.example.org

set -eu

cd "$(dirname "$0")"

if [ $# -ne 2 ]; then
    echo "Usage: $0 <matrix-domain> <rtc-domain>" >&2
    exit 1
fi
MATRIX_DOMAIN=$1
RTC_DOMAIN=$2

if [ -e .env ] || [ -e config ]; then
    echo ".env or config/ already exists; remove them to start over." >&2
    exit 1
fi

rand() { openssl rand -hex 32; }
AS_TOKEN=$(rand)
HS_TOKEN=$(rand)
LIVEKIT_API_SECRET=$(rand)
REGISTRATION_SECRET=$(rand)

umask 077
mkdir config

render() {
    sed -e "s/matrix-rtc\.example\.com/$RTC_DOMAIN/g" \
        -e "s/matrix\.example\.com/$MATRIX_DOMAIN/g" \
        -e "s/@AS_TOKEN@/$AS_TOKEN/" \
        -e "s/@HS_TOKEN@/$HS_TOKEN/" \
        -e "s/@REGISTRATION_SECRET@/$REGISTRATION_SECRET/" \
        "templates/$1" > "config/$1"
    # Readable by the container users (Synapse runs as uid 991). The config/
    # directory itself stays private to you.
    chmod 644 "config/$1"
}
render homeserver.yaml
render livekit.yaml
render lk-jwt-service-registration.yaml

cat > .env <<EOF
MATRIX_DOMAIN=$MATRIX_DOMAIN
RTC_DOMAIN=$RTC_DOMAIN
LIVEKIT_API_SECRET=$LIVEKIT_API_SECRET
# Whose users may publish on your SFU via federation: "*", a comma-separated
# list of server names, or empty for none (subscribe only).
REMOTE_CAN_PUBLISH=*
EOF

echo "Done. Review config/ and .env, then run: docker compose up -d"
