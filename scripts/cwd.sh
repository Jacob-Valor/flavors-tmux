#!/usr/bin/env bash
# Usage: cwd.sh [path] [--style capsule|calm] [--compact 0|1]; compact renders nothing.
# Gated by @flavors-tmux_show_cwd in flavors.tmux; no per-refresh option read.
set -euo pipefail

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$CURRENT_DIR/themes.sh"
source "$CURRENT_DIR/render.sh"
parse_render_args "$@"
[[ "$COMPACT" == 0 ]] || exit 0

PATH_ARG="${POSITIONAL[0]:-$PWD}"
BASENAME=$(basename "$PATH_ARG")

GIT_ROOT=$(cd "$PATH_ARG" && git rev-parse --show-toplevel 2>/dev/null) || true
if [ -n "$GIT_ROOT" ]; then
  REPO_NAME=$(basename "$GIT_ROOT")
  if [ "$REPO_NAME" = "$BASENAME" ]; then
    DISPLAY="$REPO_NAME"
  else
    DISPLAY="${REPO_NAME}/${BASENAME}"
  fi
else
  DISPLAY="$BASENAME"
fi

# tmux re-expands #() output: escape # so a directory name can't inject styles.
printf '%s%s\n' "$(render_quiet "$STYLE" "󰉋" "$(run_bold "${THEME[foreground]}" "${DISPLAY//#/##}")")" "$(render_gap "$STYLE")"
