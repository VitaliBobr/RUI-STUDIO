#!/bin/sh
# A native arm64 host, or configure the GNU cross-linker and a test runner first.
set -eu
cd "$(dirname "$0")/.."
target=aarch64-unknown-linux-gnu
cargo build --locked --release --target "$target" -p rui-greeting
cargo test --locked --release --target "$target" -p rui-runtime -p rui-compiler -p rui-greeting
cargo run --locked --release --target "$target" -p rui-greeting -- --smoke
