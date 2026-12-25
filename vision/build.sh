#!/usr/bin/env bash
# The camera maths, Rust -> js/cam/vision.wasm (committed, so the site needs no build). Needs: rustup target add wasm32-unknown-unknown
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/vision.wasm ../js/cam/vision.wasm
node sources.mjs > built.txt # tests/rust.test.js: was the source changed without a new build?
ls -l ../js/cam/vision.wasm
