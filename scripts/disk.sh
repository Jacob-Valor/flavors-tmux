#!/usr/bin/env bash
# Disk widget — Bash fallback of `flavors_tmux disk`.
# Usage: disk.sh <pane_path> [--threshold N] [--style capsule|calm] [--compact 0|1]
# Shows free% of the filesystem holding <pane_path> (df -Pk, cached 300 s per
# path) only when it is below N (default 10). Gated by @flavors-tmux_show_disk
# in flavors.tmux.
set -euo pipefail

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$CURRENT_DIR/themes.sh"
source "$CURRENT_DIR/render.sh"
parse_render_args "$@"

DISK_PATH="${POSITIONAL[0]:-}"
[[ -n "$DISK_PATH" ]] || exit 0
[[ "$THRESHOLD" =~ ^[0-9]+$ ]] || THRESHOLD=10

# The cache holds the free percentage only; the threshold applies after it.
CACHE_PATH=$(cache_file disk "$DISK_PATH")
FREE=$(cache_read "$CACHE_PATH" 300) || FREE=""
if [[ ! "$FREE" =~ ^[0-9]+$ ]]; then
    # POSIX df: line 2 = filesystem 1024-blocks used available capacity mount.
    FREE=$(df -Pk "$DISK_PATH" 2>/dev/null | awk 'NR == 2 && $2 > 0 { printf "%d", $4 * 100 / $2 }') || FREE=""
    [[ "$FREE" =~ ^[0-9]+$ ]] || exit 0
    cache_write "$CACHE_PATH" "$FREE"
fi

((FREE < THRESHOLD)) || exit 0
printf '%s%s\n' "$(render_module "$STYLE" "${THEME[danger]}" "$CHIP_FG" "" "$(run_bold "${THEME[foreground]}" "${FREE}%")")" "$(render_gap "$STYLE")"
