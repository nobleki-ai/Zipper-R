#!/bin/sh
# Redraws the icon and logo files in assets/ from the drawing in src/logo.rs.
#   cargo build --release && sh scripts/make-assets.sh
set -e
cd "$(dirname "$0")/.."
exe=target/release/zipper-r
[ -x "$exe" ] || exe=target/debug/zipper-r
[ -x "$exe" ] || { echo "Build first: cargo build" >&2; exit 1; }
mkdir -p assets
"$exe" --write-ico assets/zipper-r.ico
"$exe" --write-icon assets/icon-256.png 256
"$exe" --write-icon assets/icon-512.png 512
"$exe" --write-svg assets/logo.svg
"$exe" --write-svg assets/icon.svg square
ls -l assets
