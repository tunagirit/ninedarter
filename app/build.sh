#!/usr/bin/env bash
# Builds the whole site into app/dist (a folder of plain files; works under any path, e.g. /ninedarter/).
# Needs: rustup target add wasm32-unknown-unknown · cargo install wasm-bindgen-cli --version <the one in Cargo.lock> · node
# wasm-opt (package binaryen) makes the file about a fifth smaller; it is fetched with npx when it is not installed.
#   ./build.sh          the site
#   ./build.sh --fast   without wasm-opt, for work in progress
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown -p ninedarter
tmp=target/bindgen
rm -rf "$tmp" && mkdir -p "$tmp"
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section --out-dir "$tmp" target/wasm32-unknown-unknown/release/ninedarter.wasm
if [ "${1:-}" != --fast ]; then
  opt=${WASM_OPT:-$(command -v wasm-opt || echo "npx --yes --package=binaryen@123.0.0 wasm-opt")}
  # only what every browser of the last years knows; --all-features writes files that browsers refuse
  $opt --enable-bulk-memory --enable-bulk-memory-opt --enable-sign-ext --enable-mutable-globals --enable-nontrapping-float-to-int --enable-multivalue --enable-reference-types -Oz "$tmp/ninedarter_bg.wasm" -o "$tmp/ninedarter_bg.wasm"
fi
node tools/site.mjs "$tmp" dist
