#!/bin/sh
# Force regeneration in a second target directory if CARGO_TARGET_DIR is set.
set -eu
cd "$(dirname "$0")/.."
before=$(cksum examples/greeting/src/*/mod.rs)
cargo build --locked --release -p rui-greeting
test "$before" = "$(cksum examples/greeting/src/*/mod.rs)"
