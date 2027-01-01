#!/usr/bin/env bash
# Tests the ordering, builds the WebAssembly component and zips the installable plugin into dist/.
# Needs Rust with the wasm32-unknown-unknown target, and wasm-tools or jco (npm i -g @bytecodealliance/jco).
set -euo pipefail; cd "$(dirname "$0")"
cargo test -q; cargo build -q --release --lib --target wasm32-unknown-unknown
W=target/wasm32-unknown-unknown/release/plugin.wasm; D=dist/explode-studio; rm -rf dist; mkdir -p $D
if command -v wasm-tools >/dev/null; then wasm-tools component new $W -o $D/plugin.wasm; else ${JCO:-jco} new $W -o $D/plugin.wasm; fi
cp plugin.json README.md $D/; cp -R assets/icons $D/; (cd $D && zip -qr ../explode-studio.zip .); ls -l dist/explode-studio.zip
