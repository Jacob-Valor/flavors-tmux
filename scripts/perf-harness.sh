#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# Perf regression harness.
#
# Benchmarks the Rust binary's render latencies (cold + warm) for the widgets
# that matter in the statusline hot path, and exits non-zero if a warm render
# regresses beyond a threshold vs. a recorded baseline.
#
# Usage:
#   bash scripts/perf-harness.sh            # run + compare to baseline
#   bash scripts/perf-harness.sh --update   # (re)record the baseline
#
# Baselines are stored in .perf-baseline.json next to this script. Latency is
# machine-specific: record the baseline on the machine that compares against
# it (CI runs this step as informational only).
# ---------------------------------------------------------------------------
set -euo pipefail

if [[ -z "${EPOCHREALTIME:-}" ]]; then
	echo "perf-harness: bash >= 5 required (EPOCHREALTIME)" >&2
	exit 1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"
BASELINE_FILE="${SCRIPT_DIR}/.perf-baseline.json"

# Warm renders must not exceed baseline by more than this fraction (e.g. 0.5 = +50%).
# Cold renders are noisy (empty caches, first git invocation) so they're informational only.
WARM_TOLERANCE=0.5

BIN="$("$SCRIPT_DIR/build-binary.sh")" || {
	echo "BUILD FAILED" >&2
	exit 1
}

# Each benchmark gets its own XDG_CACHE_HOME so it never touches the user's
# caches; cold runs wipe it before every render.
CACHE_ROOT="$(mktemp -d)"
trap 'rm -rf "$CACHE_ROOT"' EXIT
export XDG_CACHE_HOME="$CACHE_ROOT/cache"
mkdir -p "$XDG_CACHE_HOME"

# --- Benchmarks ------------------------------------------------------------
# run_bench <n> <cold:0|1> <cmd...>: runs cmd n times, prints the mean
# latency in ms. Aborts the harness if any render exits non-zero, so a broken
# binary can never be "benchmarked" as fast.

N_WARM=50
N_COLD=5

now_us() {
	local t="${EPOCHREALTIME/[.,]/}"
	echo "$((10#$t))"
}

run_bench() {
	local n="$1" cold="$2"
	shift 2
	local total=0 t0 t1 rc
	for ((i = 0; i < n; i++)); do
		if [[ "$cold" == 1 ]]; then
			rm -rf "$XDG_CACHE_HOME"
			mkdir -p "$XDG_CACHE_HOME"
		fi
		t0=$(now_us)
		rc=0
		"$@" >/dev/null 2>"$CACHE_ROOT/stderr" || rc=$?
		t1=$(now_us)
		if [[ $rc -ne 0 ]]; then
			echo "perf-harness: '$*' exited $rc" >&2
			cat "$CACHE_ROOT/stderr" >&2
			exit 1
		fi
		total=$((total + t1 - t0))
	done
	awk -v us="$total" -v n="$n" 'BEGIN { printf "%.2f", us / n / 1e3 }'
}

STATUS=("$BIN" status --theme hard --style capsule --compact 0 --pane-path "$PROJECT_DIR")
W4=cwd,git,battery,datetime
W8=cwd,git,wb-git,kubernetes,gpg-ssh,cpu,battery,datetime

# Warm up caches for the widget set
run_bench 1 0 "${STATUS[@]}" "$W8" >/dev/null

WARM_4WIDGET=$(run_bench "$N_WARM" 0 "${STATUS[@]}" "$W4")
WARM_WBGIT=$(run_bench "$N_WARM" 0 "${STATUS[@]}" wb-git)
WARM_MAX=$(run_bench "$N_WARM" 0 "${STATUS[@]}" "$W8")
COLD_4WIDGET=$(run_bench "$N_COLD" 1 "${STATUS[@]}" "$W4")

echo "=== Perf harness (mean per render) ==="
echo "  warm  4-widget : ${WARM_4WIDGET} ms"
echo "  warm  wb-git   : ${WARM_WBGIT} ms"
echo "  warm  8-widget : ${WARM_MAX} ms"
echo "  cold  4-widget : ${COLD_4WIDGET} ms (informational)"

if [[ "${1:-}" == "--update" ]]; then
	cat >"$BASELINE_FILE" <<EOF
{
  "warm_4widget_ms": ${WARM_4WIDGET},
  "warm_wbgit_ms": ${WARM_WBGIT},
  "warm_maxwidget_ms": ${WARM_MAX},
  "cold_4widget_ms": ${COLD_4WIDGET},
  "recorded": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "host": "$(uname -sm)"
}
EOF
	echo ""
	echo "Baseline recorded to ${BASELINE_FILE}"
	exit 0
fi

if [[ ! -f "$BASELINE_FILE" ]]; then
	echo ""
	echo "No baseline found. Run: bash scripts/perf-harness.sh --update"
	exit 0
fi

# --- Compare to baseline ---------------------------------------------------
baseline_value() {
	sed -nE "s/.*\"$1\": *([0-9.]+).*/\1/p" "$BASELINE_FILE"
}
BASE_4=$(baseline_value warm_4widget_ms)
BASE_WB=$(baseline_value warm_wbgit_ms)
BASE_MAX=$(baseline_value warm_maxwidget_ms)

fail=0
check_regression() {
	local label="$1" current="$2" baseline="$3"
	local limit
	limit=$(awk -v b="$baseline" -v t="$WARM_TOLERANCE" 'BEGIN { printf "%.2f", b * (1 + t) }')
	if awk -v c="$current" -v l="$limit" 'BEGIN { exit !(c > l) }'; then
		echo "  FAIL: ${label} ${current} ms exceeds ${limit} ms (baseline ${baseline} ms, +${WARM_TOLERANCE})" >&2
		fail=1
	else
		echo "  ok:   ${label} ${current} ms (baseline ${baseline} ms)"
	fi
}

echo ""
echo "=== Baseline comparison (warm, tolerance +${WARM_TOLERANCE}) ==="
check_regression "4-widget" "$WARM_4WIDGET" "$BASE_4"
check_regression "wb-git" "$WARM_WBGIT" "$BASE_WB"
check_regression "max-widget" "$WARM_MAX" "$BASE_MAX"

if [[ $fail -ne 0 ]]; then
	echo ""
	echo "PERF REGRESSION DETECTED — warm renders slower than baseline." >&2
	echo "If the change is intentional, re-record: bash scripts/perf-harness.sh --update" >&2
	exit 1
fi

echo ""
echo "Perf OK: all warm renders within tolerance."
