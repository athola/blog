#!/usr/bin/env bash
# Fails on a color written into component code, such as `color:#4b655a`. The
# browser's own color for its frame (`theme-color`) can't be a token.
# All colors come from the @theme tokens in style/tailwind.css.
set -euo pipefail

cd "$(dirname "$0")/.."

colors=$(grep -rnE '#([0-9a-fA-F]{6}|[0-9a-fA-F]{3})\b' app/src frontend/src --include='*.rs' |
    grep -vE '\.content\("#[0-9a-f]{6}"\)$' || true)
if [ -n "$colors" ]; then
    echo "$colors" >&2
    echo "Give the element a class, and the class a token such as --color-link." >&2
    echo "Tokens: style/tailwind.css. Rules: docs/design-decisions.md." >&2
    exit 1
fi
echo "No colors outside the tokens."
