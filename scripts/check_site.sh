#!/usr/bin/env bash
# Checks that a running site shows a post and that every asset it links loads.
# A page without posts also answers 200, so the status alone proves nothing.
#
# Usage: scripts/check_site.sh BASE_URL POST_TITLE
set -euo pipefail

base_url=${1:?usage: check_site.sh BASE_URL POST_TITLE}
title=${2:?usage: check_site.sh BASE_URL POST_TITLE}

page=$(curl -fsS --max-time 30 "$base_url/")
if ! grep -qF "$title" <<<"$page"; then
    echo "error: the home page does not show the post \"$title\"" >&2
    exit 1
fi

# Addresses under the directories that hold built and static files.
asset_paths() {
    grep -oE "/(pkg|fonts|public)/[^\"'()<>&; \\]+" | sort -u
}

assets=$(asset_paths <<<"$page" || true)
for extension in css js wasm; do
    if ! grep -qE "^/pkg/.+\.$extension$" <<<"$assets"; then
        echo "error: the home page links no .$extension file under /pkg/" >&2
        exit 1
    fi
done

# Fonts are only named in the stylesheet.
while read -r stylesheet; do
    css=$(curl -fsS --max-time 30 "$base_url$stylesheet")
    assets+=$'\n'$(asset_paths <<<"$css" || true)
done < <(grep -E '^/pkg/.+\.css$' <<<"$assets")

failed=0
while read -r asset; do
    status=$(curl -sS --max-time 30 -o /dev/null -w '%{http_code}' "$base_url$asset" || true)
    echo "$status $asset"
    [ "$status" = "200" ] || failed=1
done < <(sort -u <<<"$assets" | sed '/^$/d')

if [ "$failed" -ne 0 ]; then
    echo "error: the site links files that do not load" >&2
    exit 1
fi
echo "The home page shows \"$title\" and every linked file loads"
