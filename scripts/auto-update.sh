#!/usr/bin/env bash
set -euo pipefail

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/flavors-tmux"
CACHE_FILE="$CACHE_DIR/last-update-check"

AUTO_UPDATE="$(tmux show-option -gv @flavors-tmux_auto_update 2>/dev/null || echo "0")"
AUTO_UPDATE_PULL="$(tmux show-option -gv @flavors-tmux_auto_update_pull 2>/dev/null || echo "0")"
INTERVAL_HOURS="$(tmux show-option -gv @flavors-tmux_auto_update_interval 2>/dev/null || echo "24")"
BRANCH="$(tmux show-option -gv @flavors-tmux_auto_update_branch 2>/dev/null || echo "main")"

if [[ "$AUTO_UPDATE" != "1" ]]; then
    exit 0
fi

mkdir -p "$CACHE_DIR"

now=$(date +%s)
last_check=0
if [[ -f "$CACHE_FILE" ]]; then
    last_check=$(<"$CACHE_FILE")
fi
if [[ ! "$last_check" =~ ^[0-9]+$ ]]; then
    last_check=0
fi

if [[ ! "$INTERVAL_HOURS" =~ ^[0-9]+$ ]]; then
    INTERVAL_HOURS=24
fi
interval_seconds=$((INTERVAL_HOURS * 3600))
if (( now - last_check < interval_seconds )); then
    exit 0
fi

# Record the attempt before touching the network so the interval throttles
# every outcome (up to date, offline, rejected remote), not only updates.
echo "$now" > "$CACHE_FILE"

cd "$CURRENT_DIR" || exit 0

if ! git rev-parse --git-dir &>/dev/null; then
    exit 0
fi

remote_name=$(git remote 2>/dev/null | head -n 1)
if [[ -z "$remote_name" ]]; then
    exit 0
fi

remote_url=$(git config --get "remote.${remote_name}.url" 2>/dev/null || true)
if [[ -z "$remote_url" ]]; then
    exit 0
fi

# Verify remote URL is the expected flavors-tmux repository (CWE-494).
# This prevents a compromised or swapped remote from injecting malicious code.
# Normalize the URL: strip any protocol/git prefix, then check host and path.
normalized="$(echo "$remote_url" | sed 's|^[a-z]*://||;s|^git::@||;s|/$||')"
if [[ ! "$normalized" =~ ^github\.com/Jacob-Valor/flavors-tmux(\.git)?$ && ! "$normalized" =~ ^git@github\.com:Jacob-Valor/flavors-tmux(\.git)?$ ]]; then
    tmux display-message "flavors-tmux: auto-update skipped — remote URL '${remote_url}' is not the expected repository"
    exit 0
fi

local_head=$(git rev-parse HEAD 2>/dev/null || true)
# Match the exact ref: a bare "$BRANCH" pattern also matches refs/heads/*/$BRANCH.
remote_head=$(git ls-remote "$remote_name" "refs/heads/$BRANCH" 2>/dev/null | awk 'NR == 1 {print $1}')

if [[ -z "$local_head" || -z "$remote_head" ]]; then
    exit 0
fi

if [[ "$local_head" == "$remote_head" ]]; then
    exit 0
fi

if [[ "$AUTO_UPDATE_PULL" == "1" ]]; then
    tmux display-message "flavors-tmux: updating plugin..."
    if git pull "$remote_name" "$BRANCH" --ff-only &>/dev/null; then
        if command -v cargo &>/dev/null; then
            cargo build --release &>/dev/null || true
        fi
        tmux display-message "flavors-tmux: plugin updated — reload tmux config to apply"
    else
        tmux display-message "flavors-tmux: auto-update failed — check git status"
    fi
else
    tmux display-message "flavors-tmux: update available — run prefix + U in TPM or cd to plugin dir and git pull"
fi
