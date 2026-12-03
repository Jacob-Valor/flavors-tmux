#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# Git status widget — Bash fallback of `flavors_tmux git-status`.
# Usage: git-status.sh <pane_path> [--style capsule|calm] [--compact 0|1]
# One `git status --porcelain=v2 --branch --show-stash` call supplies the
# branch, ahead/behind, changed/untracked/conflict and stash counts.
# ---------------------------------------------------------------------------
set -euo pipefail

SHOW_GIT=$(tmux show-option -gv @flavors-tmux_show_git 2>/dev/null || echo 1)
if [ "$SHOW_GIT" == "0" ]; then
	exit 0
fi

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" 2>/dev/null && pwd)"
source "$CURRENT_DIR/themes.sh"
source "$CURRENT_DIR/render.sh"
parse_render_args "$@"

[[ -n "${POSITIONAL[0]:-}" ]] || exit 0
cd "${POSITIONAL[0]}" || exit 1

# Output cache (mtime TTL, same tradeoff as the Rust binary): a fresh hit
# skips every git call. Keyed by repo path, style, compact and theme.
CACHE_PATH=$(cache_file git "$(pwd -P) $STYLE $COMPACT $SELECTED_THEME $TRANSPARENT_THEME")
if cache_read "$CACHE_PATH" 2; then
	exit 0
fi

V2_OUTPUT=$(git status --porcelain=v2 --branch --show-stash 2>/dev/null || git status --porcelain=v2 --branch 2>/dev/null) || exit 0

BRANCH=$(echo "$V2_OUTPUT" | grep "^# branch.head " | cut -d' ' -f3-) || true
if [[ -z "$BRANCH" || "$BRANCH" == "(detached)" ]]; then
	exit 0
fi
if [[ ${#BRANCH} -gt 25 ]]; then
	BRANCH="${BRANCH:0:25}..."
fi

AHEAD=0
BEHIND=0
AB_LINE=$(echo "$V2_OUTPUT" | grep "^# branch.ab ") || true
if [[ -n "$AB_LINE" ]]; then
	AHEAD=$(echo "$AB_LINE" | sed -n 's/.*+\([0-9]*\).*/\1/p')
	BEHIND=$(echo "$AB_LINE" | sed -n 's/.*-\([0-9]*\).*/\1/p')
	AHEAD=${AHEAD:-0}
	BEHIND=${BEHIND:-0}
fi

# Changed: ordinary/renamed entries whose XY pair is not "..".
CHANGED=$(echo "$V2_OUTPUT" | grep -E "^[12] " | grep -cvE "^[12] \.\. ") || true
UNTRACKED=$(echo "$V2_OUTPUT" | grep -c "^?") || true
CONFLICTS=$(echo "$V2_OUTPUT" | grep -c "^u") || true
STASH=$(echo "$V2_OUTPUT" | sed -n 's/^# stash //p') || true
STASH=${STASH:-0}

INSERTIONS=0
DELETIONS=0
if [[ $CHANGED -gt 0 ]]; then
	read -r INSERTIONS DELETIONS < <(git diff --numstat HEAD 2>/dev/null | awk 'NF==3 {ins+=$1; del+=$2} END {printf("%d %d", ins, del)}') || true
	INSERTIONS=${INSERTIONS:-0}
	DELETIONS=${DELETIONS:-0}
fi

if ((CONFLICTS > 0 || BEHIND > 0)); then
	CHIP=${THEME[danger]}
elif ((CHANGED > 0 || UNTRACKED > 0 || STASH > 0 || AHEAD > 0)); then
	CHIP=${THEME[warning]}
else
	CHIP=${THEME[success]}
fi

LABEL=""
if [[ "$COMPACT" == 0 ]]; then
	LABEL=$(run_bold "${THEME[foreground]}" "${BRANCH//#/##}")
fi

# count_run COLOR TEXT: a bold count run; in compact mode the first run
# starts without its leading space.
count_run() {
	local sep=" "
	[[ -z "$LABEL" ]] && sep=""
	LABEL+=$(run_bold "$1" "${sep}$2")
}
((CHANGED > 0)) && count_run "${THEME[warning]}" " ${CHANGED}"
((INSERTIONS > 0)) && count_run "${THEME[success]}" " ${INSERTIONS}"
((DELETIONS > 0)) && count_run "${THEME[danger]}" " ${DELETIONS}"
((UNTRACKED > 0)) && count_run "${THEME[muted]}" " ${UNTRACKED}"
((STASH > 0)) && count_run "${THEME[info_bright]}" " ${STASH}"
((CONFLICTS > 0)) && count_run "${THEME[danger_bright]}" "󰅘 ${CONFLICTS}"
((AHEAD > 0)) && count_run "${THEME[info_bright]}" "↑${AHEAD}"
((BEHIND > 0)) && count_run "${THEME[danger]}" "↓${BEHIND}"

OUTPUT="$(render_module "$STYLE" "$CHIP" "$CHIP_FG" "" "$LABEL")$(render_gap "$STYLE")"
printf '%s\n' "$OUTPUT"
cache_write "$CACHE_PATH" "$OUTPUT"
exit 0
