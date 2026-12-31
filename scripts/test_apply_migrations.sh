#!/usr/bin/env bash
# Runs apply_migrations.sh twice on a throwaway database with rows from before
# the current schema, as an upgrade of the live site does.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
export PATH="$HOME/.surrealdb:$PATH"

port=${DB_PORT:-8011}
export SURREAL_ADDRESS="http://127.0.0.1:$port"
export SURREAL_NS=test SURREAL_DB=old-site SURREAL_ROOT_USER=root SURREAL_ROOT_PASS=root

version=$(surreal version) || true
if [[ $version != 4.* ]]; then
    echo "error: SurrealDB 4 must be on PATH (make install-surrealdb), not: ${version:-none}" >&2
    exit 1
fi
if curl -fs --max-time 5 "$SURREAL_ADDRESS/health"; then
    echo "error: port $port is in use. Set DB_PORT to a free one." >&2
    exit 1
fi

surreal start --log warn --user root --pass root --bind "127.0.0.1:$port" memory &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for _ in $(seq 60); do
    if curl -fs --max-time 5 "$SURREAL_ADDRESS/health"; then break; fi
    kill -0 "$server" # stops the script if the server did
    sleep 0.5
done

# Reads statements from stdin. Prints their results, or fails if one of them did.
sql() {
    curl -fsS --max-time 30 -u root:root -H 'Accept: application/json' \
        -H "Surreal-NS: $SURREAL_NS" -H "Surreal-DB: $SURREAL_DB" \
        --data-binary @- "$SURREAL_ADDRESS/sql" |
        jq -ce 'if all(.[]; .status == "OK") then map(.result) else error(tostring) end'
}

sql >/dev/null <<'SQL'
DEFINE NAMESPACE test; USE NS test; DEFINE DATABASE `old-site`;
SQL
sql >/dev/null <<'SQL'
DEFINE TABLE author SCHEMALESS; DEFINE TABLE post SCHEMALESS;
CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
CREATE post:old SET title = 'Old', summary = 'S', body = 'B', tags = [],
    author = author:ada, slug = 'old', is_published = true, total_views = 3,
    show_cta = false, created_at = d'2020-01-01T00:00:00Z',
    updated_at = d'2020-02-02T00:00:00Z';
SQL

scripts/apply_migrations.sh
scripts/apply_migrations.sh

actual=$(sql <<<'SELECT slug, updated_at, comment_count FROM post')
expected='[[{"comment_count":0,"slug":"old","updated_at":"2020-02-02T00:00:00Z"}]]'
if [ "$(jq -cS . <<<"$actual")" != "$expected" ]; then
    echo "error: the old post is now $actual, not $expected" >&2
    exit 1
fi
echo "An old database migrates, twice, and keeps its data"
