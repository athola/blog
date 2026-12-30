#!/usr/bin/env bash
# Runs the production image the way App Platform does, against a throwaway
# database with one published post, and checks the page it serves.
#
# Usage: scripts/test_image.sh IMAGE
# The browser test at the end needs Node 22 and Chrome. It is only skipped
# outside CI, if Chrome is missing.
set -euo pipefail

image=${1:?usage: test_image.sh IMAGE}
cd "$(dirname "${BASH_SOURCE[0]}")/.."

DB_IMAGE=surrealdb/surrealdb:v4.1.6@sha256:355f4b43bcd57c5f32f4c9e9c0750569e572cd7b903cd4e6f75c0d55c895946b
DB_PORT=${DB_PORT:-8000}
SITE_PORT=${SITE_PORT:-8080}
POST_TITLE="Image test post"

# App Platform runs this command, not the CMD in the Dockerfile.
run_command=$(sed -nE "s/^ *run_command: *[\"']?([^\"']*)[\"']?$/\1/p" .do/app.yaml)
if [ -z "$run_command" ]; then
    echo "error: .do/app.yaml has no run_command" >&2
    exit 1
fi

suffix=$$
network="image-test-$suffix"
database="image-test-db-$suffix"
site="image-test-site-$suffix"

cleanup() {
    status=$?
    if [ "$status" -ne 0 ]; then
        docker logs "$database" 2>&1 | tail -30 || true
        docker logs "$site" 2>&1 | tail -80 || true
    fi
    docker rm -f "$site" "$database" >/dev/null 2>&1 || true
    docker network rm "$network" >/dev/null 2>&1 || true
}
trap cleanup EXIT

# Usage: wait_for CONTAINER URL. Fails if the container stops or 60 seconds pass.
wait_for() {
    for _ in $(seq 1 60); do
        if curl -fsS --max-time 5 "$2" >/dev/null 2>&1; then
            return 0
        fi
        if [ "$(docker inspect -f '{{.State.Running}}' "$1")" != "true" ]; then
            echo "error: container $1 stopped" >&2
            return 1
        fi
        sleep 1
    done
    echo "error: $2 did not answer 200 within a minute" >&2
    return 1
}

docker network create "$network" >/dev/null
docker run -d --name "$database" --network "$network" -p "127.0.0.1:$DB_PORT:8000" \
    "$DB_IMAGE" start --user root --pass root --bind 0.0.0.0:8000 memory >/dev/null
wait_for "$database" "http://127.0.0.1:$DB_PORT/health"

export SURREAL_ADDRESS="http://127.0.0.1:$DB_PORT"
export SURREAL_NS=test SURREAL_DB=test SURREAL_ROOT_USER=root SURREAL_ROOT_PASS=root
scripts/apply_migrations.sh

created=$(curl -fsS -u root:root -H 'Accept: application/json' \
    -H 'Surreal-NS: test' -H 'Surreal-DB: test' --data-binary @- \
    "$SURREAL_ADDRESS/sql" <<SQL
CREATE author:test SET name = 'Test', email = 'test@example.com';
CREATE post:test SET title = '$POST_TITLE', summary = 'A summary', body = 'Text',
    tags = ['test'], author = author:test, is_published = true;
SQL
)
if ! jq -e 'all(.[]; .status == "OK")' <<<"$created" >/dev/null; then
    echo "error: the test post was refused: $created" >&2
    exit 1
fi

# The LEPTOS_ settings come from the image itself, so the test fails without them.
echo "Starting $image with: $run_command"
# shellcheck disable=SC2086 # run_command is a command line, not one word
docker run -d --name "$site" --network "$network" -p "127.0.0.1:$SITE_PORT:8080" \
    -e SURREAL_ADDRESS="http://$database:8000" \
    -e SURREAL_NS=test \
    -e SURREAL_DB=test \
    -e SURREAL_ROOT_USER=root \
    -e SURREAL_ROOT_PASS=root \
    "$image" $run_command >/dev/null

wait_for "$site" "http://127.0.0.1:$SITE_PORT/health"
# The route in the App Platform health check; it answers 503 until the database does.
wait_for "$site" "http://127.0.0.1:$SITE_PORT/ready"
scripts/check_site.sh "http://127.0.0.1:$SITE_PORT" "$POST_TITLE"

# Development mode would allow the first, and leave out the second.
headers=$(curl -fsS --max-time 30 -D - -o /dev/null "http://127.0.0.1:$SITE_PORT/")
if grep -qF "'unsafe-eval'" <<<"$headers" ||
    ! grep -qi '^strict-transport-security:' <<<"$headers"; then
    echo "error: the image serves development security headers" >&2
    exit 1
fi

if [ -n "${CI:-}" ] || command -v "${CHROME:-google-chrome}" >/dev/null 2>&1; then
    node scripts/browser_test.mjs "http://127.0.0.1:$SITE_PORT"
else
    echo "warning: Chrome is not installed, so the browser test did not run" >&2
fi
