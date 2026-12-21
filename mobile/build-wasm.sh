#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
rustup target add wasm32-unknown-unknown
if ! command -v wasm-bindgen >/dev/null 2>&1 || [ "$(wasm-bindgen --version)" != "wasm-bindgen 0.2.100" ]; then
    cargo install wasm-bindgen-cli --version 0.2.100 --locked
fi
cargo build --manifest-path mobile/wasm-core/Cargo.toml --release --target wasm32-unknown-unknown
wasm-bindgen mobile/wasm-core/target/wasm32-unknown-unknown/release/rui_mobile_core.wasm --target web --out-dir mobile/wasm --out-name rui_mobile_core
