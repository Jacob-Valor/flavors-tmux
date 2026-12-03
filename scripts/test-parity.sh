#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# Bash / Rust output parity test harness
# ---------------------------------------------------------------------------
# Verifies that the Rust binary and the Bash fallback scripts produce
# identical output. Nothing is skipped: the harness starts its own private
# tmux server (the Bash scripts read their theme from tmux options) and
# builds throwaway git repositories for the git-status scenarios, so it never
# touches your tmux sessions, options or repositories.
#
# Requires: bash >= 4, tmux, git.
#
# Usage:
#   bash scripts/test-parity.sh
# ---------------------------------------------------------------------------
set -euo pipefail

if ((BASH_VERSINFO[0] < 4)); then
    echo "test-parity.sh: bash >= 4 required (macOS: brew install bash)" >&2
    exit 1
fi
for tool in tmux git; do
    command -v "$tool" &>/dev/null || { echo "test-parity.sh: $tool is required" >&2; exit 1; }
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"
BIN="$("$SCRIPT_DIR/build-binary.sh")" || { echo "BUILD FAILED" >&2; exit 1; }

# Isolate widget caches (cwd/git/forge) from the user's and between runs.
WORK_DIR="$(mktemp -d)"
export XDG_CACHE_HOME="$WORK_DIR/cache"

# Private tmux server: every `tmux` call below, including those made by the
# Bash scripts, talks to a socket inside WORK_DIR instead of the user's server.
unset TMUX SELECTED_THEME TRANSPARENT_THEME
export TMUX_TMPDIR="$WORK_DIR"
tmux new-session -d -s parity

cleanup() {
    tmux kill-server 2>/dev/null || true
    rm -rf "$WORK_DIR"
}
trap cleanup EXIT

PASS=0
FAIL=0

check() {
    local label="$1"
    local expected="$2"
    local actual="$3"
    if [[ "$expected" == "$actual" ]]; then
        PASS=$((PASS + 1))
    else
        FAIL=$((FAIL + 1))
        echo "  FAIL: $label" >&2
        echo "    rust: '$expected'" >&2
        echo "    bash: '$actual'" >&2
    fi
}

# Run the Bash scripts with the interpreter running this harness: on macOS a
# bare `bash` from PATH can be the system 3.2, which the scripts reject.
run_bash() {
    "$BASH" "$@"
}

# Run a snippet with the Bash theme loaded from the current tmux options.
with_bash_theme() {
    "$BASH" -c "source '${SCRIPT_DIR}/themes.sh' 2>/dev/null; $1"
}

echo "=== flavors-tmux Bash/Rust Parity Tests ==="
echo ""

# ---------------------------------------------------------------------------
# Custom number parity (no tmux needed)
# ---------------------------------------------------------------------------
echo "--- custom-number ---"
for style in arabic fsquare hsquare dsquare super sub earabic hide; do
    for id in "0" "1" "9" "42" "123" "9876543210"; do
        rust_out="$("$BIN" custom-number "$id" "$style" 2>/dev/null)" || true
        bash_out="$(run_bash "${SCRIPT_DIR}/custom-number.sh" "$id" "$style" 2>/dev/null)" || true
        check "custom-number $id $style" "$rust_out" "$bash_out"
    done
done

# Test invalid format (both should return non-zero)
rust_fails=false
"$BIN" custom-number "42" "invalid" &>/dev/null || rust_fails=true
bash_fails=false
run_bash "${SCRIPT_DIR}/custom-number.sh" "42" "invalid" &>/dev/null || bash_fails=true
if $rust_fails && $bash_fails; then
    PASS=$((PASS + 1))
else
    FAIL=$((FAIL + 1))
    echo "  FAIL: custom-number 42 invalid (both should exit non-zero)" >&2
    echo "    rust: $( $rust_fails && echo 'fail ✓' || echo 'ok ✗ (exit 0)' )" >&2
    echo "    bash: $( $bash_fails && echo 'fail ✓' || echo 'ok ✗ (exit 0)' )" >&2
fi

# ---------------------------------------------------------------------------
# Everything below reads theme colors through tmux options
# ---------------------------------------------------------------------------
# Transparency off for consistent background colors; enable the widgets
# whose Bash scripts gate on their own show_* option.
tmux set-option -g @flavors-tmux_transparent 0
tmux set-option -g @flavors-tmux_show_cwd 1
tmux set-option -g @flavors-tmux_show_git 1

# -----------------------------------------------------------------------
# Theme color parity
# -----------------------------------------------------------------------
echo ""
echo "--- theme colors ---"

# All semantic color keys (matching the Theme struct fields)
COLOR_KEYS=(
    background foreground surface surface_alt
    primary primary_bright on_primary on_primary_bright
    success success_bright danger danger_bright
    warning info info_bright accent accent_bright
    emphasis muted forge_github forge_gitlab forge_codeberg
)

themes=()
while IFS= read -r theme; do
    themes+=("$theme")
done < <("$BIN" theme-list 2>/dev/null)

for theme in "${themes[@]}"; do
    tmux set-option -g @flavors-tmux_theme "$theme"
    # One Bash invocation per theme: print every key in COLOR_KEYS order.
    bash_vals=()
    while IFS= read -r val; do
        bash_vals+=("$val")
    done < <(with_bash_theme "for k in ${COLOR_KEYS[*]}; do echo \"\${THEME[\$k]:-}\"; done")

    for i in "${!COLOR_KEYS[@]}"; do
        key="${COLOR_KEYS[$i]}"
        rust_val="$("$BIN" theme "$theme" "$key" 2>/dev/null)" || true
        check "theme=$theme key=$key" "$rust_val" "${bash_vals[$i]:-}"
    done
done

# -----------------------------------------------------------------------
# Theme list parity: every Rust theme must resolve in Bash, and Bash's
# VALID_THEMES (flavors.tmux) must list exactly the same names.
# -----------------------------------------------------------------------
echo ""
echo "--- theme-list ---"
rust_list="$(printf '%s\n' "${themes[@]}" | sort)"
bash_list="$("$BASH" -c "
    eval \"\$(awk '/^VALID_THEMES=\\(/ { f = 1 } f { print } f && /\\)\$/ { exit }' '${PROJECT_DIR}/flavors.tmux')\"
    printf '%s\n' \"\${VALID_THEMES[@]}\"
" | sort)" || true
check "theme-list identical" "$rust_list" "$bash_list"

tmux set-option -g @flavors-tmux_theme hard

# -----------------------------------------------------------------------
# Every per-widget comparison runs in both styles and both compact modes:
# compare_widget <label> "<rust args>" "<bash script + args>" [normalizer]
# (args are word-split; paths in this harness contain no spaces).
# -----------------------------------------------------------------------
STYLES=(capsule calm)
COMPACTS=(0 1)

# shellcheck disable=SC2086  # word splitting of the argument strings is intended
compare_widget() {
    local label="$1" rust_args="$2" bash_args="$3" norm="${4:-cat}" style compact r b
    for style in "${STYLES[@]}"; do
        for compact in "${COMPACTS[@]}"; do
            r="$("$BIN" $rust_args --style "$style" --compact "$compact" 2>/dev/null | $norm)" || true
            b="$(run_bash $bash_args --style "$style" --compact "$compact" 2>/dev/null | $norm)" || true
            check "$label style=$style compact=$compact" "$r" "$b"
        done
    done
}

# Guard against a vacuous pass: capsule output of the Rust side must render.
# shellcheck disable=SC2086  # $1 holds the Rust arguments
check_renders() {
    local out
    out="$("$BIN" $1 2>/dev/null)" || true
    check "$2 renders" "non-empty" "${out:+non-empty}"
}

tmux set-option -g @flavors-tmux_show_kubernetes 1
tmux set-option -g @flavors-tmux_show_gpg_ssh_agent 1

# -----------------------------------------------------------------------
# CWD widget parity: outside a repo, repo root, repo subdirectory
# -----------------------------------------------------------------------
echo ""
echo "--- cwd ---"
for dir in "$WORK_DIR" "$PROJECT_DIR" "$PROJECT_DIR/src"; do
    compare_widget "cwd $dir" "cwd --theme hard $dir" "${SCRIPT_DIR}/cwd.sh $dir"
done
check_renders "cwd --theme hard $PROJECT_DIR" "cwd"

# -----------------------------------------------------------------------
# Git status widget parity on throwaway repositories covering every
# indicator and chip colour: clean, changes + insertions/deletions +
# untracked + stash, ahead only, behind only, ahead + behind, stash only,
# untracked only, merge conflict, long non-ASCII branch name (character-
# based trimming), and a directory outside any repository.
# -----------------------------------------------------------------------
echo ""
echo "--- git-status ---"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GIT_AUTHOR_NAME=parity GIT_AUTHOR_EMAIL=parity@example.invalid
export GIT_COMMITTER_NAME=parity GIT_COMMITTER_EMAIL=parity@example.invalid
g() { git -C "$1" "${@:2}" >/dev/null 2>&1; }

# new_repo <dir> [branch]: repository with one commit of a 3-line file.
new_repo() {
    mkdir -p "$1"
    g "$1" init -b "${2:-main}"
    printf 'one\ntwo\nthree\n' >"$1/file.txt"
    g "$1" add file.txt
    g "$1" commit -m init
}

# commit_file <repo> <name>: commit a new one-line file.
commit_file() {
    printf '%s\n' "$2" >"$1/$2"
    g "$1" add "$2"
    g "$1" commit -m "$2"
}

GIT_FIXTURES="$WORK_DIR/git"

new_repo "$GIT_FIXTURES/clean"

new_repo "$GIT_FIXTURES/dirty"
printf 'stashed\n' >>"$GIT_FIXTURES/dirty/file.txt"
g "$GIT_FIXTURES/dirty" stash
printf 'one\nTWO\nthree\nfour\nfive\n' >"$GIT_FIXTURES/dirty/file.txt"
printf 'new\n' >"$GIT_FIXTURES/dirty/untracked.txt"

new_repo "$GIT_FIXTURES/stash"
printf 'stashed\n' >>"$GIT_FIXTURES/stash/file.txt"
g "$GIT_FIXTURES/stash" stash

new_repo "$GIT_FIXTURES/untracked"
printf 'new\n' >"$GIT_FIXTURES/untracked/untracked.txt"

# Shared remote: `upstream` ends ahead 1 / behind 1, `ahead` ahead 1,
# `behind` behind 1.
g "$WORK_DIR" init --bare -b main "$GIT_FIXTURES/remote.git"
new_repo "$GIT_FIXTURES/upstream"
g "$GIT_FIXTURES/upstream" remote add origin "$GIT_FIXTURES/remote.git"
g "$GIT_FIXTURES/upstream" push -u origin main
g "$WORK_DIR" clone "$GIT_FIXTURES/remote.git" "$GIT_FIXTURES/ahead"
g "$WORK_DIR" clone "$GIT_FIXTURES/remote.git" "$GIT_FIXTURES/behind"
g "$WORK_DIR" clone "$GIT_FIXTURES/remote.git" "$GIT_FIXTURES/other"
commit_file "$GIT_FIXTURES/other" remote.txt
g "$GIT_FIXTURES/other" push
g "$GIT_FIXTURES/upstream" fetch
g "$GIT_FIXTURES/behind" fetch
commit_file "$GIT_FIXTURES/upstream" local.txt
commit_file "$GIT_FIXTURES/ahead" ahead.txt

new_repo "$GIT_FIXTURES/conflict"
g "$GIT_FIXTURES/conflict" checkout -b side
printf 'side\n' >"$GIT_FIXTURES/conflict/file.txt"
g "$GIT_FIXTURES/conflict" commit -am side
g "$GIT_FIXTURES/conflict" checkout main
printf 'main\n' >"$GIT_FIXTURES/conflict/file.txt"
g "$GIT_FIXTURES/conflict" commit -am main
g "$GIT_FIXTURES/conflict" merge side || true

new_repo "$GIT_FIXTURES/unicode" "aaaaaaaaaaaaaaaaaaaaaaaaé-feature-branch"

mkdir -p "$GIT_FIXTURES/not-a-repo"

for scenario in clean dirty stash untracked upstream ahead behind conflict unicode not-a-repo; do
    dir="$GIT_FIXTURES/$scenario"
    compare_widget "git-status $scenario" "git-status --theme hard $dir" "${SCRIPT_DIR}/git-status.sh $dir"
done
for scenario in clean dirty stash untracked upstream ahead behind conflict unicode; do
    check_renders "git-status --theme hard $GIT_FIXTURES/$scenario" "git-status $scenario"
done

# Transparent bar: BAR becomes `default`, chip glyphs keep the real hex.
tmux set-option -g @flavors-tmux_transparent 1
compare_widget "git-status dirty transparent" "git-status --theme hard --transparent $GIT_FIXTURES/dirty" \
    "${SCRIPT_DIR}/git-status.sh $GIT_FIXTURES/dirty"
tmux set-option -g @flavors-tmux_transparent 0

# -----------------------------------------------------------------------
# Forge (wb-git) parity from a pre-seeded cache: both read the same
# `provider pr review issue bug ci` line, so no network is involved. The
# Rust cache file name is a Rust hash, so a cold Rust run (which writes a
# placeholder and refreshes in the background) creates it in a private
# cache directory; the harness waits for the refresh, then overwrites it.
# -----------------------------------------------------------------------
echo ""
echo "--- wb-git-status ---"
WB_REPO="$GIT_FIXTURES/clean"
WB_REAL="$(cd "$WB_REPO" && pwd -P)"
WB_RUST_CACHE="$WORK_DIR/wb-rust-cache"
XDG_CACHE_HOME="$WB_RUST_CACHE" "$BIN" wb-git-status --theme hard "$WB_REPO" >/dev/null 2>&1 || true
wb_rust_file=""
for _ in $(seq 50); do
    wb_rust_file="$(compgen -G "$WB_RUST_CACHE/flavors-tmux/wb-*" | head -n 1)" || true
    [[ -n "$wb_rust_file" ]] && break
    sleep 0.1
done
# Let the detached refresh (no remote: a single `git remote` call) finish.
sleep 1
wb_bash_file="$("$BASH" -c "source '${SCRIPT_DIR}/themes.sh'; source '${SCRIPT_DIR}/render.sh'; cache_file wb '$WB_REAL'")"
if [[ -z "$wb_rust_file" ]]; then
    FAIL=$((FAIL + 1))
    echo "  FAIL: wb-git-status: Rust cache file not created" >&2
else
    for seed in "none 0 0 0 0 none" "github 2 0 0 0 none" "github 2 0 1 0 ok" \
        "github 0 0 0 0 run" "gitlab 3 0 0 2 fail" "github 4 2 0 0 ok" "codeberg 1 0 3 0 none"; do
        printf '%s\n' "$seed" >"$wb_rust_file"
        printf '%s\n' "$seed" >"$wb_bash_file"
        for style in "${STYLES[@]}"; do
            for compact in "${COMPACTS[@]}"; do
                r="$(XDG_CACHE_HOME="$WB_RUST_CACHE" "$BIN" wb-git-status --theme hard "$WB_REPO" \
                    --cache-ttl 300 --style "$style" --compact "$compact" 2>/dev/null)" || true
                b="$(run_bash "${SCRIPT_DIR}/wb-git-status.sh" "$WB_REPO" 300 \
                    --style "$style" --compact "$compact" 2>/dev/null)" || true
                check "wb-git-status '$seed' style=$style compact=$compact" "$r" "$b"
            done
        done
        if [[ "$seed" != none* ]]; then
            r="$(XDG_CACHE_HOME="$WB_RUST_CACHE" "$BIN" wb-git-status --theme hard "$WB_REPO" --cache-ttl 300 2>/dev/null)" || true
            check "wb-git-status '$seed' renders" "non-empty" "${r:+non-empty}"
        fi
    done
fi

# -----------------------------------------------------------------------
# Datetime parity: Bash emits a strftime format that tmux expands; expand
# it with date(1). The format is taken from flavors.tmux's own
# datetime_format(). Retry once if the minute rolls over mid-comparison.
# -----------------------------------------------------------------------
echo ""
echo "--- datetime ---"
datetime_fn="$(awk '/^datetime_format\(\) \{/ { f = 1 } f { print } f && /^\}/ { exit }' "${PROJECT_DIR}/flavors.tmux")"
if [[ -z "$datetime_fn" ]]; then
    FAIL=$((FAIL + 1))
    echo "  FAIL: datetime_format() not found in flavors.tmux" >&2
else
    for style in "${STYLES[@]}"; do
        for fmt in 24H 12H hide; do
            bash_fmt="$("$BASH" -c "source '${SCRIPT_DIR}/themes.sh' 2>/dev/null
                source '${SCRIPT_DIR}/render.sh'
                show_time=1; time_format=$fmt; style=$style
                $datetime_fn
                datetime_format")" || true
            for _ in 1 2; do
                rust_dt="$("$BIN" datetime --theme hard --format "$fmt" --style "$style" 2>/dev/null)" || true
                bash_dt="$(date +"$bash_fmt")"
                [[ "$rust_dt" == "$bash_dt" ]] && break
            done
            check "datetime --format $fmt style=$style" "$rust_dt" "$bash_dt"
        done
    done
    check_renders "datetime --theme hard --format 24H" "datetime"
fi

# -----------------------------------------------------------------------
# CPU/memory structural parity: usage values (and the chip colour derived
# from them) are sampled independently, so normalize numbers and the
# success/warning/danger chip colour; layout, icons and the remaining
# colours must still match.
# -----------------------------------------------------------------------
echo ""
echo "--- cpu-memory ---"
CHIP_COLORS="$("$BIN" theme hard success)|$("$BIN" theme hard warning)|$("$BIN" theme hard danger)"
normalize_cpu() {
    sed -E "s/${CHIP_COLORS}/CHIP/g; s/[0-9]+%/N%/g"
}
compare_widget "cpu-memory" "cpu-memory --theme hard" "${SCRIPT_DIR}/cpu-memory.sh" normalize_cpu
check_renders "cpu-memory --theme hard" "cpu-memory"

# -----------------------------------------------------------------------
# Disk parity: threshold 101 always shows (free% normalized, it is sampled
# per side), threshold 0 never shows.
# -----------------------------------------------------------------------
echo ""
echo "--- disk ---"
normalize_disk() {
    sed -E 's/[0-9]+%/N%/g'
}
compare_widget "disk threshold=101" "disk --theme hard $WORK_DIR --threshold 101" \
    "${SCRIPT_DIR}/disk.sh $WORK_DIR --threshold 101" normalize_disk
compare_widget "disk threshold=0" "disk --theme hard $WORK_DIR --threshold 0" \
    "${SCRIPT_DIR}/disk.sh $WORK_DIR --threshold 0"
check_renders "disk --theme hard $WORK_DIR --threshold 101" "disk"

# -----------------------------------------------------------------------
# Environment-dependent widgets (battery, kubernetes, gpg/ssh agent): both
# sides probe the same machine, so they must agree whatever it has.
# -----------------------------------------------------------------------
echo ""
echo "--- battery / kubernetes / gpg-ssh ---"
compare_widget "battery" "battery --theme hard --low-threshold 20" "${SCRIPT_DIR}/battery-widget.sh '' 20"
compare_widget "kubernetes" "kubernetes --theme hard" "${SCRIPT_DIR}/kubernetes.sh"
compare_widget "gpg-ssh" "gpg-ssh-agent --theme hard" "${SCRIPT_DIR}/gpg-ssh-agent.sh"

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
echo ""
echo "=== Results ==="
echo "  passed: $PASS"
echo "  failed: $FAIL"

if [[ $FAIL -gt 0 ]]; then
    echo ""
    echo "PARITY CHECK FAILED — $FAIL mismatches found."
    exit 1
fi

echo "All parity checks passed."
