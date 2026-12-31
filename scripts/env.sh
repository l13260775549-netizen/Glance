#!/bin/bash
# Run from the repository root. A system Rust toolchain also works.
if [[ -x "$PWD/work/tools/cargo/bin/cargo" ]]; then
  export CARGO_HOME="$PWD/work/tools/cargo"
  export RUSTUP_HOME="$PWD/work/tools/rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/work/target}"
# Avoid embedding the builder's home directory in panic messages. Encoded flags
# preserve spaces in paths. Respect users supplying their own rustc options.
if [[ -z "${CARGO_ENCODED_RUSTFLAGS:-}" && -z "${RUSTFLAGS:-}" ]]; then
  export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/local"$'\x1f'"--remap-path-prefix=$PWD=/glance"$'\x1f'"--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
fi
