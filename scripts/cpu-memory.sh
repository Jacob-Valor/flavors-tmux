#!/usr/bin/env bash
# CPU/memory widget — Bash fallback of `flavors_tmux cpu-memory`.
# Usage: cpu-memory.sh [--style capsule|calm] [--compact 0|1]
set -euo pipefail

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$CURRENT_DIR/themes.sh"
source "$CURRENT_DIR/render.sh"
parse_render_args "$@"

CPU_PERCENT=0
MEM_PERCENT=0

case "$(uname -s)" in
    Linux)
        # Take two samples to calculate instantaneous CPU usage
        read -r _ USER1 NICE1 SYSTEM1 IDLE1 IOWAIT1 IRQ1 SOFTIRQ1 STEAL1 _ < /proc/stat
        TOTAL1=$((USER1 + NICE1 + SYSTEM1 + IDLE1 + IOWAIT1 + IRQ1 + SOFTIRQ1 + STEAL1))
        IDLE_TOTAL1=$((IDLE1 + IOWAIT1))

        sleep 0.02

        read -r _ USER2 NICE2 SYSTEM2 IDLE2 IOWAIT2 IRQ2 SOFTIRQ2 STEAL2 _ < /proc/stat
        TOTAL2=$((USER2 + NICE2 + SYSTEM2 + IDLE2 + IOWAIT2 + IRQ2 + SOFTIRQ2 + STEAL2))
        IDLE_TOTAL2=$((IDLE2 + IOWAIT2))

        TOTAL_DELTA=$((TOTAL2 - TOTAL1))
        IDLE_DELTA=$((IDLE_TOTAL2 - IDLE_TOTAL1))
        if [[ $TOTAL_DELTA -gt 0 ]]; then
            CPU_PERCENT=$(( (TOTAL_DELTA - IDLE_DELTA) * 100 / TOTAL_DELTA ))
        fi

        read -r MEM_TOTAL MEM_AVAILABLE < <(awk '/^MemTotal:/{total=$2} /^MemAvailable:/{avail=$2} /^MemFree:/{if (!avail) free=$2} END{printf "%d %d\n", total, avail ? avail : free}' /proc/meminfo) || true
        if [[ -n $MEM_TOTAL && $MEM_TOTAL -gt 0 && -n $MEM_AVAILABLE ]]; then
            MEM_PERCENT=$(( (MEM_TOTAL - MEM_AVAILABLE) * 100 / MEM_TOTAL ))
        fi
        ;;
    Darwin)
        # `top -l 1` costs ~140 ms per call; summing per-process %CPU from `ps`
        # (a short decaying average) costs ~10 ms. Normalised by core count.
        CPU_PERCENT=$(ps -A -o %cpu= 2>/dev/null | awk -v ncpu="$(sysctl -n hw.ncpu 2>/dev/null || echo 1)" '
            { s += $1 }
            END { t = (ncpu > 0) ? s / ncpu : 0; if (t > 100) t = 100; printf "%d", t }') || CPU_PERCENT=0

        # Same page buckets as the Rust widget: used = active + inactive + wired.
        MEM_PERCENT=$(vm_stat 2>/dev/null | awk '
            /^Pages free:/       { f = $3 }
            /^Pages active:/     { a = $3 }
            /^Pages inactive:/   { i = $3 }
            /^Pages wired down:/ { w = $4 }
            END { t = f + a + i + w; printf "%d", (t > 0) ? (a + i + w) * 100 / t : 0 }') || MEM_PERCENT=0
        ;;
    *)
        CPU_PERCENT=0
        MEM_PERCENT=0
        ;;
esac

# Chip colour follows the busier of the two.
MAX_PERCENT=$((CPU_PERCENT > MEM_PERCENT ? CPU_PERCENT : MEM_PERCENT))
CHIP=${THEME[success]}
if ((MAX_PERCENT >= 80)); then
    CHIP=${THEME[danger]}
elif ((MAX_PERCENT >= 50)); then
    CHIP=${THEME[warning]}
fi

FG=${THEME[foreground]}
if [[ "$COMPACT" == 1 ]]; then
    LABEL=$(run_plain "$FG" "${MAX_PERCENT}%")
else
    LABEL="$(run_plain "$FG" "${CPU_PERCENT}%")$(run_bold "${THEME[muted]}" " 󰘚 ")$(run_plain "$FG" "${MEM_PERCENT}%")"
fi
printf '%s%s\n' "$(render_module "$STYLE" "$CHIP" "$CHIP_FG" "󰍛" "$LABEL")" "$(render_gap "$STYLE")"
