#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
printf 'RUI revision %s\n' "$(git rev-parse --verify HEAD 2>/dev/null || echo archive)"
rustc -Vv
cargo -V
cargo fmt --all -- --check
cargo build --release --locked -p rui-empty
sh ci/codegen.sh
tree=$(cargo tree --locked -p rui-greeting --edges normal --prefix none --format '{p}')
if printf '%s\n' "$tree" | grep -Ei '^(rui-studio|studio-core|rui-compiler|rui-build|rui-cli|[a-z_-]*ecs|mobius|rad-builder) '; then
    echo 'Unexpected runtime dependency' >&2
    exit 1
fi
cargo run --release --locked -p rui-greeting -- --smoke
cargo build --release --locked -p rui-studio -p rui-cli
cargo run --release --locked -p rui-cli -- check examples/greeting/src/greeting/view.rui
cargo test --release --locked --workspace
cargo clippy --release --locked --all-targets --workspace -- -D warnings
