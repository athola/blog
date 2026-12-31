#!/usr/bin/env bash
# What the image runs as /app/blog: applies the migrations, then starts the
# server. If they fail the container stops, so a version whose schema can't be
# applied never becomes ready.
set -euo pipefail

app_dir=${APP_DIR:-/app}
trap 'exit 143' TERM

# The migrations need the root login and an address. The server also accepts
# other logins, and then somebody has to migrate the database by hand.
for name in SURREAL_ADDRESS SURREAL_NS SURREAL_DB SURREAL_ROOT_USER SURREAL_ROOT_PASS; do
    if [ -z "${!name:-}" ]; then
        echo "warning: $name is not set, so the migrations are not applied" >&2
        exec "$app_dir/server"
    fi
done

# The server accepts ws:// and wss:// too, and an address without a protocol.
case $SURREAL_ADDRESS in
    ws://*) url="http://${SURREAL_ADDRESS#ws://}" ;;
    wss://*) url="https://${SURREAL_ADDRESS#wss://}" ;;
    *://*) url=$SURREAL_ADDRESS ;;
    *) url="${SURREAL_PROTOCOL:-http}://$SURREAL_ADDRESS" ;;
esac
url=${url%/}

attempts=${DATABASE_ATTEMPTS:-60}
until curl -fs --max-time 5 "$url/health" >/dev/null; do
    attempts=$((attempts - 1))
    if [ "$attempts" -le 0 ]; then
        echo "error: the database does not answer" >&2
        exit 1
    fi
    echo "Waiting for the database"
    sleep 2
done

SURREAL_ADDRESS=$url "$app_dir/scripts/apply_migrations.sh"
exec "$app_dir/server"
