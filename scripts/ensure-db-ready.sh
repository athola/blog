#!/usr/bin/env bash
# Makes the local development database ready: starts SurrealDB if nothing
# answers at SURREAL_HOST, then creates the namespace, database and schema.
# Existing data is kept. `make reset-db` deletes it.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

REQUIRED_MAJOR=3
SURREAL_HOST=${SURREAL_HOST:-127.0.0.1:8000}
SURREAL_NAMESPACE_USER=${SURREAL_NAMESPACE_USER:-}
SURREAL_NAMESPACE_PASS=${SURREAL_NAMESPACE_PASS:-}
DB_FILE=${DB_FILE:-rustblog.db}
PID_DIR=${PID_DIR:-target/tmp}
export SURREAL_ROOT_USER=${SURREAL_ROOT_USER:-root}
export SURREAL_ROOT_PASS=${SURREAL_ROOT_PASS:-root}
export SURREAL_NS=${SURREAL_NS:-rustblog}
export SURREAL_DB=${SURREAL_DB:-rustblog}
export SURREAL_ADDRESS="http://$SURREAL_HOST"

# This script changes the schema, so it must not reach a remote database.
case "$SURREAL_HOST" in
    127.0.0.1:* | localhost:*) ;;
    *)
        echo "error: SURREAL_HOST is $SURREAL_HOST; this script only works on a local database" >&2
        exit 1
        ;;
esac

# `make install-surrealdb` installs here without changing PATH.
PATH="$HOME/.surrealdb:$PATH"

is_answering() {
    curl -fsS --max-time 5 "$SURREAL_ADDRESS/health" >/dev/null 2>&1
}

check_version() {
    local version
    if ! command -v surreal >/dev/null 2>&1; then
        echo "error: SurrealDB is not installed. Run 'make install-surrealdb'." >&2
        return 1
    fi
    version=$(surreal version)
    if [ "${version%%.*}" != "$REQUIRED_MAJOR" ]; then
        echo "error: $(command -v surreal) is version ${version%% *}, but this project needs $REQUIRED_MAJOR.x." >&2
        echo "Run 'make install-surrealdb'." >&2
        return 1
    fi
}

start_database() {
    check_version || return 1
    mkdir -p "$PID_DIR"

    echo "Starting SurrealDB on $SURREAL_HOST with data in $DB_FILE"
    surreal start --log info \
        --user "$SURREAL_ROOT_USER" --pass "$SURREAL_ROOT_PASS" \
        --bind "$SURREAL_HOST" "surrealkv:$DB_FILE" &
    local pid=$!
    echo "$pid" > "$PID_DIR/blog_db_pid.$pid"

    for _ in $(seq 1 60); do
        if ! kill -0 "$pid" 2>/dev/null; then
            rm -f "$PID_DIR/blog_db_pid.$pid"
            echo "error: SurrealDB stopped during start-up; its output is above." >&2
            echo "If it cannot read $DB_FILE, 'make reset-db' deletes the data and starts again." >&2
            return 1
        fi
        if is_answering; then
            return 0
        fi
        sleep 1
    done
    echo "error: SurrealDB (process $pid) did not answer within a minute" >&2
    return 1
}

create_namespace_user() {
    local password=${SURREAL_NAMESPACE_PASS//\\/\\\\}
    password=${password//\'/\\\'}
    curl -fsS --max-time 30 -u "$SURREAL_ROOT_USER:$SURREAL_ROOT_PASS" \
        -H 'Accept: application/json' -H "Surreal-NS: $SURREAL_NS" \
        --data-binary "DEFINE USER IF NOT EXISTS \`$SURREAL_NAMESPACE_USER\` ON NAMESPACE PASSWORD '$password' ROLES OWNER;" \
        "$SURREAL_ADDRESS/sql" | jq -e 'all(.[]; .status == "OK")' >/dev/null
}

if is_answering; then
    echo "Using the database that already answers at $SURREAL_HOST"
else
    start_database
fi

if ! scripts/apply_migrations.sh; then
    echo "error: could not set up the database at $SURREAL_HOST." >&2
    echo "If the login failed, SURREAL_ROOT_USER and SURREAL_ROOT_PASS differ from the ones it was created with." >&2
    exit 1
fi

if [ -n "$SURREAL_NAMESPACE_USER" ] && [ -n "$SURREAL_NAMESPACE_PASS" ]; then
    if ! create_namespace_user; then
        echo "error: could not create the namespace user $SURREAL_NAMESPACE_USER" >&2
        exit 1
    fi
fi

echo "The database is ready at $SURREAL_HOST"
