#!/usr/bin/env bash
# Scans every commit for secrets with gitleaks and fails if it finds one.
# List a confirmed false positive in .gitleaksignore by its fingerprint.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Versions before 8.19 have no `git` command.
if ! gitleaks git --help >/dev/null 2>&1; then
    echo "error: gitleaks is missing or older than 8.19, so nothing was scanned." >&2
    echo "Install the current release, then run this again:" >&2
    echo "  https://github.com/gitleaks/gitleaks/releases" >&2
    echo "  or: brew install gitleaks" >&2
    exit 1
fi

shallow=$(git rev-parse --is-shallow-repository)
if [ "$shallow" = "true" ]; then
    echo "error: this is a shallow clone, so most of the history cannot be scanned." >&2
    echo "Run 'git fetch --unshallow' first." >&2
    exit 1
fi

exec gitleaks git --no-banner --redact --verbose .
