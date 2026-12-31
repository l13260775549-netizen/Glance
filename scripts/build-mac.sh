#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
export MACOSX_DEPLOYMENT_TARGET=12.0
cargo test --locked --release
cargo build --locked --release --target aarch64-apple-darwin
cargo build --locked --release --target x86_64-apple-darwin
bash scripts/bundle-mac.sh "${1:-outputs}"
