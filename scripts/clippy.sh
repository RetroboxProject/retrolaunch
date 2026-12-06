#!/usr/bin/env bash
# Runs clippy with the rustup toolchain's rustc. On machines that also have a
# distro `rustc` in PATH, `cargo clippy` would build dependencies with the wrong
# compiler and fail with E0514 (incompatible rustc).
set -euo pipefail
rustc_bin="$(rustup which rustc)"
PATH="$(dirname "$rustc_bin"):$PATH" RUSTC="$rustc_bin" \
  cargo clippy --workspace --all-targets -- -D warnings "$@"
