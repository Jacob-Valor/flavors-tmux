#!/usr/bin/env bash
# Usage: wb-git-status.sh <pane_path> [cache_ttl_seconds] [--style capsule|calm] [--compact 0|1]
# Gated by @flavors-tmux_show_wbg in flavors.tmux; no per-refresh option read.
# Compact mode renders nothing.
set -euo pipefail

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${CURRENT_DIR}/themes.sh" || {
    echo "Error: Failed to source themes.sh" >&2
    exit 1
}
source "${CURRENT_DIR}/render.sh"
parse_render_args "$@"
[[ "$COMPACT" == 0 ]] || exit 0

REPO_PATH="${POSITIONAL[0]:-}"
CACHE_TTL="${POSITIONAL[1]:-300}"
[[ "$CACHE_TTL" =~ ^[0-9]+$ ]] || CACHE_TTL=300
[[ -n "$REPO_PATH" ]] && cd "$REPO_PATH" 2>/dev/null || exit 0

# urlencode TEXT: percent-encode everything but RFC 3986 unreserved bytes.
urlencode() {
  local LC_ALL=C text="$1" out="" c i
  for ((i = 0; i < ${#text}; i++)); do
    c="${text:i:1}"
    case "$c" in
      [A-Za-z0-9._~-]) out+="$c" ;;
      *) printf -v c '%%%02X' "'$c"; out+="$c" ;;
    esac
  done
  printf '%s' "$out"
}

# CI state of the latest run/pipeline on the current branch: none|ok|run|fail.
ci_github() {
  local branch res
  branch=$(git rev-parse --abbrev-ref HEAD 2>/dev/null) || { echo none; return; }
  res=$(gh run list --branch "$branch" --limit 1 --json status,conclusion \
    --jq '.[0] | if . == null then "none" else "\(.status) \(.conclusion)" end' 2>/dev/null) || { echo none; return; }
  case "$res" in
    "completed success") echo ok ;;
    completed\ *) echo fail ;;
    none | "") echo none ;;
    *) echo run ;;
  esac
}

ci_gitlab() {
  local branch res
  command -v jq &>/dev/null || { echo none; return; }
  branch=$(git rev-parse --abbrev-ref HEAD 2>/dev/null) || { echo none; return; }
  res=$(glab api "projects/:fullpath/pipelines?ref=$(urlencode "$branch")&per_page=1" 2>/dev/null \
    | jq -r '.[0].status // "none"' 2>/dev/null) || { echo none; return; }
  case "$res" in
    success) echo ok ;;
    failed | canceled) echo fail ;;
    running | pending | created) echo run ;;
    *) echo none ;;
  esac
}

# Fetch raw counts as `provider pr review issue bug ci` (same format as the
# Rust forge cache). Repos without a supported forge yield `none 0 0 0 0 none`.
compute_data() {
  local remote_url provider=""
  remote_url=$(git remote get-url origin 2>/dev/null || true)
  if [[ "$remote_url" =~ ^git@([^:]+): ]]; then
    provider="${BASH_REMATCH[1]}"
  elif [[ "$remote_url" =~ ^https://([^/]+)/ ]]; then
    provider="${BASH_REMATCH[1]}"
  fi

  local pr=0 review=0 issue=0 bug=0 res
  case "$provider" in
    github.com)
      if ! command -v gh &>/dev/null || ! command -v jq &>/dev/null; then
        echo "none 0 0 0 0 none"; return
      fi
      pr=$(gh pr list --json number --limit 100 --jq 'length' 2>/dev/null || echo 0)
      review=$(gh pr list --reviewer @me --json number --limit 100 --jq 'length' 2>/dev/null || echo 0)
      res=$(gh issue list --json "assignees,labels" --assignee @me --limit 100 2>/dev/null || echo '[]')
      issue=$(jq 'length' <<<"$res" 2>/dev/null || echo 0)
      bug=$(jq 'map(select(any(.labels[]?; .name == "bug"))) | length' <<<"$res" 2>/dev/null || echo 0)
      issue=$((issue - bug))
      echo "github $pr $review $issue $bug $(ci_github)"
      ;;
    gitlab.com)
      command -v glab &>/dev/null || { echo "none 0 0 0 0 none"; return; }
      pr=$(glab mr list 2>/dev/null | grep -cE "^\!" || true)
      review=$(glab mr list --reviewer=@me 2>/dev/null | grep -cE "^\!" || true)
      issue=$(glab issue list 2>/dev/null | grep -cE "^\#" || true)
      echo "gitlab $pr $review $issue 0 $(ci_gitlab)"
      ;;
    codeberg.org)
      # Token from environment only (CWE-522 — tmux options are world-readable).
      # Set FLAVORS_TMUX_CODEBERG_TOKEN or CODEBERG_TOKEN in your shell profile.
      local token="${FLAVORS_TMUX_CODEBERG_TOKEN:-${CODEBERG_TOKEN:-}}"
      # Reject empty tokens and non-printable characters (matches Rust is_valid_token)
      if [[ ! "$token" =~ ^[[:print:]]+$ ]] || ! command -v curl &>/dev/null || ! command -v jq &>/dev/null \
        || [[ ! "$remote_url" =~ codeberg.org[:/]([^/]+)/([^/]+)$ ]]; then
        echo "none 0 0 0 0 none"; return
      fi
      local owner_repo="${BASH_REMATCH[1]}/${BASH_REMATCH[2]%.git}"
      local api="https://codeberg.org/api/v1/repos/${owner_repo}"
      local config="header = \"Authorization: token ${token}\""
      pr=$(curl -fsS --max-time 5 -K - "${api}/pulls?state=open&limit=100" <<<"$config" 2>/dev/null | jq 'length' 2>/dev/null || echo 0)
      issue=$(curl -fsS --max-time 5 -K - "${api}/issues?state=open&limit=100" <<<"$config" 2>/dev/null | jq 'length' 2>/dev/null || echo 0)
      echo "codeberg $pr 0 $issue 0 none"
      ;;
    *) echo "none 0 0 0 0 none" ;;
  esac
}

# valid LINE: six fields `provider pr review issue bug ci`; older 5-field
# lines (before CI) are stale.
valid() {
  [[ "$1" =~ ^(github|gitlab|codeberg|none)\ [0-9]+\ [0-9]+\ [0-9]+\ [0-9]+\ (none|ok|run|fail)$ ]]
}

# Per-user TTL cache keyed by repo path, so forge APIs are queried at most
# once per @flavors-tmux_forge_cache_ttl instead of on every status refresh.
CACHE_FILE=$(cache_file wb "$(pwd -P)")
DATA=""
if ((CACHE_TTL > 0)); then
  DATA=$(cache_read "$CACHE_FILE" "$CACHE_TTL") || DATA=""
fi
if ! valid "$DATA"; then
  DATA=$(compute_data)
  cache_write "$CACHE_FILE" "$DATA"
fi

read -r PROVIDER PR_COUNT REVIEW_COUNT ISSUE_COUNT BUG_COUNT CI <<<"$DATA"
case "$PROVIDER" in
  github) ICON="" ;;
  gitlab) ICON="" ;;
  codeberg) ICON="" ;;
  *) exit 0 ;;
esac

LABEL=$(run_plain "${THEME[foreground]}" " ${PR_COUNT}")
((REVIEW_COUNT > 0)) && LABEL+=$(run_bold "${THEME[accent]}" "  ${REVIEW_COUNT}")
((ISSUE_COUNT > 0)) && LABEL+=$(run_plain "${THEME[foreground]}" "  ${ISSUE_COUNT}")
((BUG_COUNT > 0)) && LABEL+=$(run_bold "${THEME[danger]}" "  ${BUG_COUNT}")
case "$CI" in
  run) LABEL+=$(run_bold "${THEME[warning]}" " 󰦖") ;;
  fail) LABEL+=$(run_bold "${THEME[danger]}" " 󰅙") ;;
esac

if [[ "$CI" == fail ]]; then
  MODULE=$(render_module "$STYLE" "${THEME[danger]}" "$CHIP_FG" "$ICON" "$LABEL")
elif [[ "$CI" == run ]]; then
  MODULE=$(render_module "$STYLE" "${THEME[warning]}" "$CHIP_FG" "$ICON" "$LABEL")
elif ((REVIEW_COUNT > 0)); then
  MODULE=$(render_module "$STYLE" "${THEME[accent]}" "$CHIP_FG" "$ICON" "$LABEL")
else
  MODULE=$(render_quiet "$STYLE" "$ICON" "$LABEL")
fi
printf '%s%s\n' "$MODULE" "$(render_gap "$STYLE")"
