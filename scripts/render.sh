#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# Shared Bash renderer for the capsule/calm status modules. Source it after
# themes.sh. Mirrors the Rust renderer byte for byte (local spec: capsule v2):
#
#   capsule: #[fg=CHIP,bg=BAR,nobold]<CAP_L>#[fg=CHIP_FG,bg=CHIP,bold]ICON 
#            #[fg=FG,bg=SURF,nobold] LABEL#[fg=SURF,bg=BAR,nobold]<CAP_R>
#   calm:    #[fg=CHIP|muted,bg=BAR,bold]ICON LABEL
#
# A LABEL is a concatenation of runs built with run_bold / run_plain.
# Widget output = module + render_gap (" " in capsule, nothing in calm).
# ---------------------------------------------------------------------------

# shellcheck disable=SC2034  # CAP_* are used by the sourcing scripts
CAP_L=""
CAP_R=""

# Parsed by parse_render_args: STYLE (capsule|calm), COMPACT (0|1),
# THRESHOLD (disk only, empty when absent) and POSITIONAL (everything else).
STYLE=capsule
COMPACT=0
THRESHOLD=""
POSITIONAL=()

parse_render_args() {
    STYLE=capsule COMPACT=0 THRESHOLD="" POSITIONAL=()
    local opt
    while (($#)); do
        case "$1" in
            --style | --compact | --threshold)
                opt=$1
                shift
                case "$opt" in
                    --style) STYLE=${1:-} ;;
                    --compact) COMPACT=${1:-} ;;
                    --threshold) THRESHOLD=${1:-} ;;
                esac
                (($#)) && shift
                ;;
            *)
                POSITIONAL+=("$1")
                shift
                ;;
        esac
    done
    [[ "$STYLE" == calm ]] || STYLE=capsule
    [[ "$COMPACT" == 1 ]] || COMPACT=0
}

# run_bold COLOR TEXT / run_plain COLOR TEXT: one label run.
run_bold() { printf '#[fg=%s,bold]%s' "$1" "$2"; }
run_plain() { printf '#[fg=%s,nobold]%s' "$1" "$2"; }

# render_module STYLE CHIP_BG CHIP_FG ICON LABEL: module without gap.
render_module() {
    local bar="${THEME[background]}"
    if [[ "$1" == calm ]]; then
        printf '#[fg=%s,bg=%s,bold]%s %s' "$2" "$bar" "$4" "$5"
    else
        printf '#[fg=%s,bg=%s,nobold]%s#[fg=%s,bg=%s,bold]%s #[fg=%s,bg=%s,nobold] %s#[fg=%s,bg=%s,nobold]%s' \
            "$2" "$bar" "$CAP_L" "$3" "$2" "$4" \
            "${THEME[foreground]}" "${THEME[surface]}" "$5" \
            "${THEME[surface]}" "$bar" "$CAP_R"
    fi
}

# render_quiet STYLE ICON LABEL: neutral module (SURF chip, muted glyph;
# muted glyph on the bar in calm).
render_quiet() {
    if [[ "$1" == calm ]]; then
        render_module calm "${THEME[muted]}" "" "$2" "$3"
    else
        render_module capsule "${THEME[surface]}" "${THEME[muted]}" "$2" "$3"
    fi
}

# render_gap STYLE: the trailing gap a widget prints after its module.
render_gap() {
    [[ "$1" == calm ]] || printf ' '
}

# Module separator used between calm modules (status assembly only).
RENDER_CALM_SEP="#[fg=${THEME[muted]},bg=${THEME[background]},nobold] · "
: "$RENDER_CALM_SEP"

# ---------------------------------------------------------------------------
# Cache helpers: one private per-user directory, mtime TTL, atomic writes.
# ---------------------------------------------------------------------------
RENDER_CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/flavors-tmux"

# cache_file NAME KEY: path of the cache entry NAME keyed by KEY.
cache_file() {
    [[ -d "$RENDER_CACHE_DIR" ]] || { mkdir -p "${RENDER_CACHE_DIR%/*}" && mkdir -m 700 "$RENDER_CACHE_DIR"; } 2>/dev/null || true
    printf '%s/bash-%s-%s' "$RENDER_CACHE_DIR" "$1" "$(printf '%s' "$2" | cksum | cut -d' ' -f1)"
}

# cache_read FILE TTL: print the entry when written within TTL seconds.
cache_read() {
    local mtime
    [[ -f "$1" ]] || return 1
    mtime=$(stat -c %Y "$1" 2>/dev/null || stat -f %m "$1" 2>/dev/null) || return 1
    local age=$(($(date +%s) - mtime))
    ((age >= 0 && age <= $2)) || return 1
    cat "$1"
}

# cache_write FILE CONTENT: atomic replace; failures are ignored.
cache_write() {
    local tmp
    tmp=$(mktemp "$1.XXXXXX" 2>/dev/null) || return 0
    if ! { printf '%s\n' "$2" >"$tmp" && mv -f "$tmp" "$1"; } 2>/dev/null; then
        rm -f "$tmp"
    fi
}
