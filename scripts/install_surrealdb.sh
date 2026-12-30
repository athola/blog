#!/usr/bin/env bash
# Installs the SurrealDB release this project uses into ~/.surrealdb.
# The Makefile and the CI jobs both run this, so the version is set here only.
set -euo pipefail

VERSION=4.1.6
SHA256=691ce7915ef2f4e4fb6f6bd2fa83e17a10e1a7a85f2016369b26bc6b9cdda759
INSTALL_DIR="$HOME/.surrealdb"

if [ -x "$INSTALL_DIR/surreal" ] && "$INSTALL_DIR/surreal" version | grep -qF "$VERSION"; then
    echo "SurrealDB $VERSION is already installed in $INSTALL_DIR"
    exit 0
fi

if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
    echo "error: this script only installs the Linux x86_64 build." >&2
    echo "Install SurrealDB $VERSION yourself: https://surrealdb.com/install" >&2
    exit 1
fi

download_dir=$(mktemp -d)
trap 'rm -rf "$download_dir"' EXIT

echo "Downloading SurrealDB $VERSION..."
curl -fsSL --retry 3 --max-time 240 -o "$download_dir/surreal.tgz" \
    "https://download.surrealdb.com/v$VERSION/surreal-v$VERSION.linux-amd64.tgz"
echo "$SHA256  $download_dir/surreal.tgz" | sha256sum --check --quiet
tar -xzf "$download_dir/surreal.tgz" -C "$download_dir" surreal

mkdir -p "$INSTALL_DIR"
install -m 755 "$download_dir/surreal" "$INSTALL_DIR/surreal"
echo "Installed SurrealDB $VERSION in $INSTALL_DIR"
echo "The make targets find it there. To run it yourself, add that directory to your PATH."
