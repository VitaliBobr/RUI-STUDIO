#!/bin/sh
set -eu
mkdir -p /tmp/home
cp -R /opt/cargo /tmp/cargo
cp /opt/seed/Cargo.lock Cargo.lock
export HOME=/tmp/home CARGO_HOME=/tmp/cargo CARGO_NET_OFFLINE=true
exec cargo build --locked --offline --release --target x86_64-unknown-linux-gnu
