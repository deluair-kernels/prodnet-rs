#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/target"
if [[ -d .github/workflows ]] && [[ -n "$(find .github/workflows \( -name '*.yml' -o -name '*.yaml' \) -print -quit)" ]]; then
  echo "Hosted workflows are forbidden" >&2
  exit 1
fi
junk=(.status .prompt.txt .runner.sh .run.log .events.jsonl .last.md '*.DONE' 'target/*' '*/target/*' '__pycache__/*' '*/__pycache__/*' '*.log' '*.dta')
if [[ -n "$(git ls-files -- "${junk[@]}")" ]]; then
  echo "Tracked runner or build artifacts" >&2
  exit 1
fi
cargo fmt --all -- --check
export RUSTFLAGS="-C target-cpu=native"
cargo clippy --locked --workspace --all-targets --release -- -D warnings
cargo test --locked --release
cargo build --locked --release --bins
native=-march=native
case "$(uname -m)" in arm64|aarch64) native=-mcpu=native ;; esac
export PRODNET_FLAGS="-std=c11 -Wall -Wextra -Werror -O3 $native -ffp-contract=off -pthread"
for kernel in reference stress; do
  clang $PRODNET_FLAGS "benchmarks/$kernel.c" -o "target/$kernel"
done
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1 MKL_NUM_THREADS=1
python="${PYTHON:-/tmp/sota-venv/bin/python}"
if [[ ! -x "$python" ]]; then python=python3; fi
"$python" benchmarks/check.py "$@"
