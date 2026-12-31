#!/usr/bin/env bash
# Creates the namespace and database if needed, then applies every migration in
# order. Safe to run again: each migration replaces its own definitions.
#
# Uses the HTTP endpoint because `surreal sql` exits 0 when a statement fails.
#
# Environment: SURREAL_ADDRESS, SURREAL_NS, SURREAL_DB, SURREAL_ROOT_USER and
# SURREAL_ROOT_PASS, all required.
set -euo pipefail

: "${SURREAL_ADDRESS:?}" "${SURREAL_NS:?}" "${SURREAL_DB:?}"
: "${SURREAL_ROOT_USER:?}" "${SURREAL_ROOT_PASS:?}"

if ! command -v jq >/dev/null 2>&1; then
    echo "error: jq is required to check the result of each migration" >&2
    exit 1
fi

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# For curl. Everybody can read the arguments of a program, so not as one.
login() {
    LOGIN_TEXT="$SURREAL_ROOT_USER:$SURREAL_ROOT_PASS" jq -rn '"user = " + (env.LOGIN_TEXT | tojson)'
}

# Usage: run_sql [curl options]. Fails and prints the errors if a statement fails.
run_sql() {
    local response
    response=$(curl -sS --fail-with-body --max-time 60 \
        -K <(login) \
        -H 'Accept: application/json' "$@" "$SURREAL_ADDRESS/sql") || {
        echo "$response" >&2
        return 1
    }
    if ! jq -e 'type == "array" and all(.[]; .status == "OK")' <<<"$response" >/dev/null; then
        jq -r '.[]? | select(.status != "OK") | .result' <<<"$response" >&2
        return 1
    fi
}

run_sql --data-binary "DEFINE NAMESPACE IF NOT EXISTS \`$SURREAL_NS\`; USE NS \`$SURREAL_NS\`; DEFINE DATABASE IF NOT EXISTS \`$SURREAL_DB\`;"
# Every run defines all fields again. At level 4, the default for new databases,
# SurrealDB refuses that for a required field once the table has rows.
run_sql -H "Surreal-NS: $SURREAL_NS" -H "Surreal-DB: $SURREAL_DB" \
    --data-binary "ALTER DATABASE \`$SURREAL_DB\` COMPATIBILITY 3;"

for migration in migrations/*.surql; do
    echo "Applying $migration"
    if ! run_sql -H "Surreal-NS: $SURREAL_NS" -H "Surreal-DB: $SURREAL_DB" \
        --data-binary @"$migration"; then
        echo "error: $migration failed" >&2
        exit 1
    fi
done
