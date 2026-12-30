#!/usr/bin/env bash
# Stops the database servers that ensure-db-ready.sh started from this checkout.
# Servers started any other way are left alone.
set -euo pipefail

PID_DIR=${PID_DIR:-target/tmp}

shopt -s nullglob
stopped=0
for pidfile in "$PID_DIR"/blog_db_pid.*; do
    pid=$(cat "$pidfile")
    # The number may belong to another program by now.
    if [ -n "$pid" ] && [ "$(ps -o comm= -p "$pid" || true)" = "surreal" ]; then
        kill "$pid" 2>/dev/null || true
        for _ in $(seq 1 30); do
            kill -0 "$pid" 2>/dev/null || break
            sleep 0.2
        done
        kill -9 "$pid" 2>/dev/null || true
        stopped=$((stopped + 1))
    fi
    rm -f "$pidfile"
done

echo "Stopped $stopped database server(s)"
