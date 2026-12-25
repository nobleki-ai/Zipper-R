#!/bin/sh
# Takes the four pictures used in README.md (Linux / macOS). They show made-up names only (see src/demo.rs).
#   cargo build --release && sh scripts/make-screenshots.sh
set -e
cd "$(dirname "$0")/.."
exe=target/release/zipper-r
[ -x "$exe" ] || { echo "Build first: cargo build --release" >&2; exit 1; }
mkdir -p docs/screenshots
"$exe" --screenshot docs/screenshots/empty.png --demo=empty
"$exe" --screenshot docs/screenshots/open.png --demo
"$exe" --screenshot docs/screenshots/extract.png --demo=extract
"$exe" --screenshot docs/screenshots/dark.png --demo --dark
ls -l docs/screenshots
