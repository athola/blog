#!/usr/bin/env bash
# Checks how .do/app.yaml is applied: with a small live spec, and with a stand-in
# for doctl that records what it is told.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cat >"$work/live.yaml" <<'YAML'
name: alexthola-blog
region: nyc
features: [buildpack-stack=ubuntu-22]
services:
  - name: blog-web
    instance_size_slug: basic-xs
    instance_count: 1
    http_port: 8080
    health_check: {http_path: /health}
    envs:
      - {key: SURREAL_ROOT_PASS, type: SECRET, value: "EV[1:live:pass]"}
      - {key: SURREAL_ADDRESS, value: "https://db.example.com"}
      - {key: X_BEARER_TOKEN, type: SECRET, value: "EV[1:live:token]"}
      - {key: RUST_ENV, value: development}
YAML

scripts/merge_app_spec.py .do/app.yaml "$work/live.yaml" >"$work/merged.yaml" 2>"$work/log"
python3 - "$work/merged.yaml" "$work/log" <<'PY'
import sys
import yaml

spec, log = yaml.safe_load(open(sys.argv[1])), open(sys.argv[2]).read()
web = spec["services"][0]
envs = {env["key"]: env.get("value") for env in web["envs"]}
assert envs["SURREAL_ROOT_PASS"] == "EV[1:live:pass]", "a live secret is lost"
assert envs["X_BEARER_TOKEN"] == "EV[1:live:token]", "a variable from the dashboard is lost"
assert {"key": "SURREAL_ADDRESS", "value": "https://db.example.com"} in web["envs"]
assert envs["RUST_ENV"] == "production", "the repository does not win"
assert "SMTP_HOST" not in envs, "a secret without a value is sent"
assert web["health_check"]["http_path"] == "/ready"
assert web["instance_size_slug"] == "basic-xs", "the price changes"
assert spec["features"] == ["buildpack-stack=ubuntu-22"]
assert "SMTP_HOST has no value" in log and "[RUST_ENV].value" in log
assert "EV[" not in log and "development" not in log, "the log shows values"
PY

scripts/merge_app_spec.py .do/app.yaml "$work/merged.yaml" 2>/dev/null | cmp - "$work/merged.yaml"

sed 's/"EV\[1:live:pass\]"/"****"/' "$work/live.yaml" >"$work/masked.yaml"
if scripts/merge_app_spec.py .do/app.yaml "$work/masked.yaml" >/dev/null 2>&1; then
    echo "error: a masked secret was accepted" >&2
    exit 1
fi

sed 's/type: SECRET, value: "EV\[1:live:pass\]"/value: "plain"/' "$work/live.yaml" >"$work/plain.yaml"
if scripts/merge_app_spec.py .do/app.yaml "$work/plain.yaml" >/dev/null 2>"$work/log"; then
    echo "error: a password in plain text was accepted" >&2
    exit 1
fi
grep -q 'SURREAL_ROOT_PASS is not encrypted' "$work/log"

# The whole script, with a stand-in for docker, which runs doctl.
mkdir "$work/bin"
cat >"$work/bin/docker" <<'SH'
#!/usr/bin/env bash
shift 6
echo "$*" >>"$WORK/calls"
case "$*" in
    "apps list"*) echo "app-1 alexthola-blog"; echo "app-2 other" ;;
    "apps spec get app-1"*) cat "$WORK/$LIVE" ;;
    *) cat >"$WORK/sent.yaml" ;;
esac
SH
chmod +x "$work/bin/docker"
apply() { WORK=$work LIVE=$1 PATH="$work/bin:$PATH" DIGITALOCEAN_ACCESS_TOKEN=test scripts/apply_app_settings.sh >/dev/null 2>&1; }

apply live.yaml
cmp "$work/sent.yaml" "$work/merged.yaml"
grep -q '^apps update app-1 .*--update-sources' "$work/calls"
rm "$work/calls"
apply merged.yaml
if grep -q '^apps update' "$work/calls"; then
    echo "error: settings that did not change started a deployment" >&2
    exit 1
fi
if apply masked.yaml; then exit 1; fi
echo "The live settings are merged correctly"
