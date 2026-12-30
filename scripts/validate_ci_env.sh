#!/usr/bin/env bash
# Checks that the CI image test gives the server the settings it needs in
# production, so a missing one shows up here and not 20 minutes into the build.
#
# Usage: scripts/validate_ci_env.sh [TEST_SCRIPT [DOCKERFILE]]
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
test_script=${1:-scripts/test_image.sh}
dockerfile=${2:-Dockerfile}

# Keep in step with check() in server/src/config.rs.
required=(RUST_ENV SURREAL_NS SURREAL_DB)
credentials=(
    "SURREAL_ROOT_USER SURREAL_ROOT_PASS"
    "SURREAL_NAMESPACE_USER SURREAL_NAMESPACE_PASS"
    "SURREAL_USERNAME SURREAL_PASSWORD"
)

# Only `-e NAME=` options of docker run and ENV lines reach the server.
provided=$(
    sed -nE 's/^ *-e ([A-Z_]+)=.*/\1/p' "$test_script"
    sed -nE 's/^ENV ([A-Z_]+)=.*/\1/p' "$dockerfile"
)

has() {
    local name
    for name in "$@"; do
        grep -qx "$name" <<<"$provided" || return 1
    done
}

errors=0
for name in "${required[@]}"; do
    if ! has "$name"; then
        echo "error: $name is set in neither $test_script nor $dockerfile" >&2
        errors=1
    fi
done

found=0
for pair in "${credentials[@]}"; do
    # shellcheck disable=SC2086 # each entry holds two names
    if has $pair; then found=1; fi
done
if [ "$found" -eq 0 ]; then
    echo "error: $test_script passes no complete pair of database credentials" >&2
    errors=1
fi

[ "$errors" -eq 0 ] || exit 1
echo "[validate-ci-env]: the image test sets every setting production needs"
