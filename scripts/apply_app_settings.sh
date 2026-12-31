#!/usr/bin/env bash
# Applies .do/app.yaml to the live app and waits for the deployment.
# Needs DIGITALOCEAN_ACCESS_TOKEN, with the scopes app:read and app:update.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

if [ -z "${DIGITALOCEAN_ACCESS_TOKEN:-}" ]; then
    echo "::warning::DIGITALOCEAN_ACCESS_TOKEN is not set, so .do/app.yaml was not applied. See DEPLOYMENT.md."
    exit 0
fi

# doctl 2.20.0
DOCTL_IMAGE=digitalocean/doctl@sha256:29c1eecdc02acb21ab8e5d80fffe9d5a30001cceb8f2ea89c191c450fe34cfa8
doctl() { docker run --rm -i -e DIGITALOCEAN_ACCESS_TOKEN "$DOCTL_IMAGE" "$@"; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

name=$(sed -n 's/^name: *//p' .do/app.yaml)
app=$(doctl apps list --format ID,Spec.Name --no-header | awk -v name="$name" '$2 == name { print $1 }')
if [ "$(wc -w <<<"$app")" != 1 ]; then
    echo "error: found $(wc -w <<<"$app") apps called $name, not one" >&2
    exit 1
fi

# --show, because a masked value would replace the secret. They are encrypted.
doctl apps spec get "$app" --show >"$work/live.yaml"
scripts/merge_app_spec.py .do/app.yaml "$work/live.yaml" >"$work/merged.yaml"
if python3 -c 'import sys, yaml; a, b = (yaml.safe_load(open(p)) for p in sys.argv[1:]); sys.exit(a != b)' \
    "$work/live.yaml" "$work/merged.yaml"; then
    echo "The live app has these settings already"
    exit 0
fi

# Checks the whole spec, and changes nothing. The answer holds the spec, so only
# print the error if there is one.
doctl apps propose --app "$app" --spec - --format AppNameAvailable <"$work/merged.yaml" >/dev/null
doctl apps update "$app" --spec - --update-sources --wait --format ID <"$work/merged.yaml" >/dev/null
echo "Applied .do/app.yaml, and the deployment succeeded"
