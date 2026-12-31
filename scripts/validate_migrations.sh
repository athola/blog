#!/usr/bin/env bash
# Checks the syntax of the migrations with the SurrealDB CLI. Prefers the one
# that `make install-surrealdb` installs. Without any, it fails in CI only.
set -euo pipefail

cd "$(dirname "$0")/.."

surreal="$HOME/.surrealdb/surreal"
if [ ! -x "$surreal" ] && ! surreal=$(command -v surreal); then
    echo "SurrealDB CLI not found. Install it with: make install-surrealdb" >&2
    if [ -n "${CI:-}" ]; then exit 1; fi
    echo "Migrations not checked." >&2
    exit 0
fi

"$surreal" --version
"$surreal" validate "migrations/*.surql"
