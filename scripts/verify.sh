#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
if [[ -d .github/workflows ]] && [[ -n "$(find .github/workflows \( -name '*.yml' -o -name '*.yaml' \) -print -quit)" ]]; then
  echo "Hosted workflows are forbidden" >&2
  exit 1
fi
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --release
cargo build --release --bins
clang -std=c11 -Wall -Wextra -Werror -O3 -ffp-contract=off benchmarks/reference.c -o target/reference
export UV_CACHE_DIR="${UV_CACHE_DIR:-$PWD/target/uv-cache}"
uv run --no-project --with scipy python benchmarks/check.py
