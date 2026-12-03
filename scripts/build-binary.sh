#!/usr/bin/env bash
# Builds the release binary (incremental, so it is never stale) and prints
# its absolute path. Used by the parity, pill and perf scripts.
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$PROJECT_DIR"

cargo build --release --locked >&2
printf '%s/target/release/flavors_tmux\n' "$PROJECT_DIR"
