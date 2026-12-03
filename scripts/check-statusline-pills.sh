#!/usr/bin/env bash
# ---------------------------------------------------------------------------
# Regression guard for the capsule status line in flavors.tmux.
#
# The session capsule chip must pair primary with the theme-designed
# on_primary (prefix: warning with background, icon swapped to the prefix
# key glyph). The active-window capsule chip must pair primary_bright with
# on_primary_bright rather than an unrelated field whose contrast is not
# guaranteed by the theme system (see git history for the incident).
#
# Every built-in theme must meet WCAG AA for bold text (>= 3:1) on those
# pairs and on every chip colour that carries a `background` glyph.
# ---------------------------------------------------------------------------
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"
FILE="${PROJECT_DIR}/flavors.tmux"

# WCAG AA minimum for bold text.
MIN_CONTRAST=3.0

fail=0

assert_contains() {
    local desc="$1" pattern="$2"
    if ! grep -qF -- "$pattern" "$FILE"; then
        echo "FAIL: $desc" >&2
        echo "  expected to find literal text: $pattern" >&2
        fail=1
    fi
}

# shellcheck disable=SC2016
assert_contains \
    "session chip bg must be primary (warning while the prefix is active)" \
    'session_chip_bg="#{?client_prefix,$(cond_esc "${THEME[warning]}"),$(cond_esc "${THEME[primary]}")}"'

# shellcheck disable=SC2016
assert_contains \
    "session chip fg must be on_primary (background while the prefix is active)" \
    'session_chip_fg="#{?client_prefix,$(cond_esc "${CHIP_FG}"),$(cond_esc "${THEME[on_primary]}")}"'

# shellcheck disable=SC2016
assert_contains \
    "session chip must paint session_chip_fg on session_chip_bg" \
    '#[fg=${session_chip_fg},bg=${session_chip_bg},bold]${session_icon_fmt} '

assert_contains \
    "prefix indicator swaps the icon inside the session chip" \
    'session_icon_fmt="#{?client_prefix,󰠠,'

# shellcheck disable=SC2016
assert_contains \
    "active-window chip must pair bg=primary_bright with fg=on_primary_bright" \
    '#[fg=${THEME[on_primary_bright]},bg=${THEME[primary_bright]},bold]${active_number} '

# --- Pill contrast across all built-in themes ------------------------------
BIN="$("$SCRIPT_DIR/build-binary.sh")" || {
    echo "BUILD FAILED" >&2
    exit 1
}

# contrast_ratio <#rrggbb> <#rrggbb>: WCAG 2.x contrast ratio, 2 decimals.
contrast_ratio() {
    awk -v a="$1" -v b="$2" '
        function chan(h,   v) {
            v = index("0123456789abcdef", substr(h, 1, 1)) - 1
            v = (v * 16 + index("0123456789abcdef", substr(h, 2, 1)) - 1) / 255
            return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ^ 2.4
        }
        function lum(hex) {
            hex = tolower(substr(hex, 2))
            return 0.2126 * chan(substr(hex, 1, 2)) + 0.7152 * chan(substr(hex, 3, 2)) + 0.0722 * chan(substr(hex, 5, 2))
        }
        BEGIN {
            la = lum(a); lb = lum(b)
            if (la < lb) { t = la; la = lb; lb = t }
            printf "%.2f", (la + 0.05) / (lb + 0.05)
        }'
}

assert_contrast() {
    local theme="$1" fg_key="$2" bg_key="$3"
    local fg bg ratio
    fg="$("$BIN" theme "$theme" "$fg_key")"
    bg="$("$BIN" theme "$theme" "$bg_key")"
    if [[ ! "$fg" =~ ^#[0-9a-fA-F]{6}$ || ! "$bg" =~ ^#[0-9a-fA-F]{6}$ ]]; then
        echo "FAIL: $theme $fg_key/$bg_key is not a pair of hex colors ('$fg' on '$bg')" >&2
        fail=1
        return
    fi
    ratio="$(contrast_ratio "$fg" "$bg")"
    if awk -v r="$ratio" -v m="$MIN_CONTRAST" 'BEGIN { exit !(r < m) }'; then
        echo "FAIL: $theme $fg_key $fg on $bg_key $bg has contrast $ratio:1 (< $MIN_CONTRAST:1)" >&2
        fail=1
    fi
}

themes=0
while IFS= read -r theme; do
    themes=$((themes + 1))
    assert_contrast "$theme" on_primary primary
    assert_contrast "$theme" on_primary_bright primary_bright
    for chip in success warning danger accent info primary; do
        assert_contrast "$theme" background "$chip"
    done
done < <("$BIN" theme-list)

if [[ $themes -eq 0 ]]; then
    echo "FAIL: '$BIN theme-list' returned no themes" >&2
    fail=1
fi

if [[ $fail -ne 0 ]]; then
    echo "" >&2
    echo "One or more statusline capsule chips no longer use a designed, readable on-color pair." >&2
    exit 1
fi

echo "OK: statusline capsule chips use designed on-color pairs with >= ${MIN_CONTRAST}:1 contrast in all ${themes} themes"
