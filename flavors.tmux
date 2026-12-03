#!/usr/bin/env bash
set -euo pipefail

# Associative arrays (themes.sh, option parsing) need bash >= 4; macOS ships
# 3.2 as /bin/bash. Fail visibly instead of leaving an unstyled bar.
if ((BASH_VERSINFO[0] < 4)); then
    tmux display-message "flavors-tmux: bash >= 4 required (found ${BASH_VERSION}); e.g. brew install bash"
    exit 0
fi

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SCRIPTS_PATH="$CURRENT_DIR/scripts"
BINARY_PATH="$CURRENT_DIR/target/release/flavors_tmux"

# ---------------------------------------------------------------------------
# Rust binary: use it only when it exists and is newer than every source
# input — a stale binary can reject new CLI flags and blank the status line.
# Otherwise (re)build it in the background and use the Bash fallback; the
# build re-runs this script on success so the binary takes over by itself.
# ---------------------------------------------------------------------------

use_binary=false
if [[ -x "$BINARY_PATH" && -z "$(find "$CURRENT_DIR/src" "$CURRENT_DIR/Cargo.toml" "$CURRENT_DIR/Cargo.lock" -newer "$BINARY_PATH" -print -quit 2>/dev/null)" ]]; then
    use_binary=true
elif command -v cargo &>/dev/null; then
    printf -v _rerun '%q' "$CURRENT_DIR/flavors.tmux"
    (cd "$CURRENT_DIR" && cargo build --release &>/dev/null && tmux run-shell -b "$_rerun" &)
fi

# Shell-quoted paths for #() commands (plugin dir may contain spaces).
printf -v BIN_Q '%q' "$BINARY_PATH"
printf -v SCRIPTS_Q '%q' "$SCRIPTS_PATH"

# ---------------------------------------------------------------------------
# Configuration option reads (single tmux roundtrip)
# ---------------------------------------------------------------------------

declare -A _opt
while IFS=' ' read -r _key _val; do
    [[ "$_key" == @flavors-tmux_* ]] && _opt["${_key#@flavors-tmux_}"]="$_val"
done < <(tmux show-options -g 2>/dev/null || true)

# Preset for themes.sh so it doesn't query tmux again.
SELECTED_THEME="${_opt[theme]:-monokai_nebula}"
TRANSPARENT_THEME="${_opt[transparent]:-0}"

source "$SCRIPTS_PATH/themes.sh" || {
    echo "Error: Failed to source themes.sh" >&2
    exit 1
}
# Capsule/calm module helpers (CAP_L/CAP_R, render_quiet, ...).
source "$SCRIPTS_PATH/render.sh"

# Validate theme name
# BEGIN_CODEGEN_VALID_THEMES
VALID_THEMES=("hard" "medium" "soft" "light" "tokyonight" "catppuccin" "dracula" "nord" "github_dark" "onedark" "solarized_dark" "solarized_light" "monokai" "monokai_nebula" "github_light" "ayu_dark" "ayu_light" "flexoki_dark" "flexoki_light" "rose_pine" "rose_pine_dawn" "everforest" "kanagawa")
# END_CODEGEN_VALID_THEMES
CUSTOM_THEME_PATH=""
if [[ "$SELECTED_THEME" =~ ^[A-Za-z0-9_-]+$ ]]; then
    CUSTOM_THEME_PATH="${HOME}/.config/flavors-tmux/themes/${SELECTED_THEME}.json"
fi
theme_valid=false
for vt in "${VALID_THEMES[@]}"; do
    [[ "$vt" == "$SELECTED_THEME" ]] && theme_valid=true && break
done
if [[ $theme_valid == false && ( -z "$CUSTOM_THEME_PATH" || ! -f "$CUSTOM_THEME_PATH" ) ]]; then
    echo "flavors-tmux: unknown theme '${SELECTED_THEME}', using 'monokai_nebula'. Available: ${VALID_THEMES[*]}" >&2
    SELECTED_THEME="monokai_nebula"
fi
window_id_style="${_opt[window_id_style]:-hsquare}"
# Free-text values: `show-options -g` quotes values with spaces/#/quotes, so
# read these individually and unquoted.
terminal_icon="$(tmux show -gqv @flavors-tmux_terminal_icon 2>/dev/null || true)"
active_terminal_icon="$(tmux show -gqv @flavors-tmux_active_terminal_icon 2>/dev/null || true)"
session_icon="$(tmux show -gqv @flavors-tmux_session_icon 2>/dev/null || true)"
terminal_icon="${terminal_icon:-}"
active_terminal_icon="${active_terminal_icon:-}"
# Escape # to ## in user-supplied icon values to prevent tmux format injection
# (CWE-94 — #(command) or #[style] embedded in icon strings).
# Also handles #{variable} injection since ##{ renders as literal #{ in tmux.
terminal_icon="${terminal_icon//#/##}"
active_terminal_icon="${active_terminal_icon//#/##}"
session_icon="${session_icon//#/##}"

style="${_opt[style]:-capsule}"
compact_width="${_opt[compact_width]:-110}"
time_format="${_opt[time_format]:-24H}"
show_time="${_opt[show_time]:-1}"
show_git="${_opt[show_git]:-1}"
show_wbg="${_opt[show_wbg]:-1}"
show_disk="${_opt[show_disk]:-1}"
disk_threshold="${_opt[disk_threshold]:-10}"

battery_name="${_opt[battery_name]:-}"
battery_low="${_opt[battery_low_threshold]:-20}"
show_battery_widget="${_opt[show_battery_widget]:-0}"
show_cpu_memory="${_opt[show_cpu_memory]:-0}"
show_kubernetes="${_opt[show_kubernetes]:-0}"
show_cwd="${_opt[show_cwd]:-0}"
show_gpg_ssh_agent="${_opt[show_gpg_ssh_agent]:-0}"
forge_cache_ttl="${_opt[forge_cache_ttl]:-300}"
auto_update="${_opt[auto_update]:-0}"
status_interval="${_opt[status_interval]:-15}"
status_left_length="${_opt[status_left_length]:-80}"
status_right_length="${_opt[status_right_length]:-150}"
show_session_in_window="${_opt[show_session_in_window]:-0}"

# Validate numeric fields and identifiers to prevent injection in #(...) shell commands
[[ "$battery_low" =~ ^[0-9]+$ ]] || battery_low=20
[[ "$forge_cache_ttl" =~ ^[0-9]+$ ]] || forge_cache_ttl=300
[[ "$status_interval" =~ ^[0-9]+$ ]] || status_interval=15
[[ "$status_interval" -ge 1 && "$status_interval" -le 3600 ]] || status_interval=15
[[ "$status_left_length" =~ ^[0-9]+$ ]] || status_left_length=80
[[ "$status_right_length" =~ ^[0-9]+$ ]] || status_right_length=150
[[ "$style" =~ ^(capsule|calm)$ ]] || style=capsule
[[ "$compact_width" =~ ^[0-9]+$ ]] || compact_width=110
[[ "$show_disk" =~ ^[01]$ ]] || show_disk=1
[[ "$disk_threshold" =~ ^[0-9]+$ && "$disk_threshold" -le 100 ]] || disk_threshold=10
[[ "$show_session_in_window" =~ ^[01]$ ]] || show_session_in_window=0
[[ "$battery_name" =~ ^[A-Za-z0-9_-]+$ ]] || battery_name=""
[[ "$time_format" =~ ^(12H|24H|hide)$ ]] || time_format=24H

transparent_arg=""
[[ "$TRANSPARENT_THEME" == "1" ]] && transparent_arg="--transparent"

# Bar colour behind capsules (themes.sh sets `default` when transparent).
BAR="${THEME[background]}"
SURF="${THEME[surface]}"
FG="${THEME[foreground]}"

# Width-dependent compact flag, evaluated by tmux on every redraw.
COMPACT="#{e|<:#{client_width},$compact_width}"

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

# Window number glyphs, no trailing space.
custom_number_format() {
    local id="$1"
    local style="$2"
    local source

    case "$id" in
        "#I") source='#{window_index}' ;;
        "#P") source='#{pane_index}' ;;
        *) source="#{l:$id}" ;;
    esac

    case "$style" in
        hide) echo "" ;;
        arabic) echo "$source" ;;
        fsquare) echo "#{s|0|󰎡|;s|1|󰎤|;s|2|󰎧|;s|3|󰎪|;s|4|󰎭|;s|5|󰎱|;s|6|󰎳|;s|7|󰎶|;s|8|󰎹|;s|9|󰎼|:$source}" ;;
        dsquare) echo "#{s|0|󰎢|;s|1|󰎥|;s|2|󰎨|;s|3|󰎫|;s|4|󰎲|;s|5|󰎯|;s|6|󰎴|;s|7|󰎷|;s|8|󰎺|;s|9|󰎽|:$source}" ;;
        super) echo "#{s|0|⁰|;s|1|¹|;s|2|²|;s|3|³|;s|4|⁴|;s|5|⁵|;s|6|⁶|;s|7|⁷|;s|8|⁸|;s|9|⁹|:$source}" ;;
        sub) echo "#{s|0|₀|;s|1|₁|;s|2|₂|;s|3|₃|;s|4|₄|;s|5|₅|;s|6|₆|;s|7|₇|;s|8|₈|;s|9|₉|:$source}" ;;
        earabic) echo "#{s|0|٠|;s|1|١|;s|2|٢|;s|3|٣|;s|4|٤|;s|5|٥|;s|6|٦|;s|7|٧|;s|8|٨|;s|9|٩|:$source}" ;;
        *) echo "#{s|0|󰎣|;s|1|󰎦|;s|2|󰎩|;s|3|󰎬|;s|4|󰎮|;s|5|󰎰|;s|6|󰎵|;s|7|󰎸|;s|8|󰎻|;s|9|󰎾|:$source}" ;;
    esac
}

# Text placed inside a #{?...} branch: tmux expands branches again, so `#`
# must be doubled (a hex colour like #F0... would otherwise expand #F),
# except in `#[` style openers, which tmux copies verbatim.
cond_esc() {
    local s="${1//#/##}"
    printf '%s' "${s//##[/#[}"
}

# Session OS icon, detected once at load.
detect_os_icon() {
    local id=""
    case "$(uname -s 2>/dev/null)" in
        Darwin) echo "" ;;
        FreeBSD) echo "" ;;
        Linux)
            if grep -qi microsoft /proc/version 2>/dev/null; then
                echo ""
                return
            fi
            [[ -r /etc/os-release ]] && id="$(. /etc/os-release && echo "${ID:-}")"
            case "$id" in
                ubuntu) echo "" ;;
                debian) echo "" ;;
                kali) echo "" ;;
                arch) echo "" ;;
                fedora) echo "" ;;
                nixos) echo "" ;;
                *) echo "" ;;
            esac
            ;;
        *) echo "" ;;
    esac
}

# Datetime module; must match `flavors_tmux datetime` output (Rust
# src/widgets/datetime.rs): module + gap (capsule) or module only (calm).
# Empty when hidden. Depends only on THEME, style, show_time, time_format.
datetime_format() {
    [[ "$show_time" == "1" ]] || return 0
    local fmt
    case "$time_format" in
        12H) fmt="%I:%M %p" ;;
        hide) return 0 ;;
        *) fmt="%H:%M" ;;
    esac
    render_quiet "$style" "󰥔" "$(run_bold "${THEME[emphasis]}" "$fmt")"
    render_gap "$style"
}

# Every option is queued and applied by a single tmux client at the end:
# one process instead of one per option (~2-3 ms each).
TMUX_CMDS=()
tset() {
    TMUX_CMDS+=(set-option -g "$1" "$2" ";")
}

tset status-left-length "$status_left_length"
tset status-right-length "$status_right_length"
# Refresh cadence: how often tmux re-runs the statusline #() commands.
# Higher = fewer subprocess spawns (and fewer forge cache expiries), lower =
# more responsive git/branch changes. Default 15s matches tmux's default.
tset status-interval "$status_interval"

tset mode-style "fg=${CHIP_FG},bg=${THEME[foreground]},reverse"

tset message-style "bg=${THEME[primary_bright]},fg=${THEME[on_primary_bright]},bold"
tset message-command-style "fg=${THEME[emphasis]},bg=${THEME[surface_alt]},bold"

tset pane-border-style "fg=${THEME[muted]}"
tset pane-active-border-style "fg=${THEME[emphasis]},bold"
tset pane-border-status off

tset status-style "fg=${FG},bg=${BAR}"

# --- Session ----------------------------------------------------------------

[[ -z "$session_icon" || "$session_icon" == "auto" ]] && session_icon="$(detect_os_icon)"
session_icon_fmt="#{?client_prefix,󰠠,$(cond_esc "$session_icon")}"
session_chip_bg="#{?client_prefix,$(cond_esc "${THEME[warning]}"),$(cond_esc "${THEME[primary]}")}"
session_chip_fg="#{?client_prefix,$(cond_esc "${CHIP_FG}"),$(cond_esc "${THEME[on_primary]}")}"

host_label=""
if [[ -n "${SSH_CONNECTION:-}" ]] || tmux show-environment -g SSH_CONNECTION &>/dev/null; then
    host_label="$(hostname -s 2>/dev/null || true)"
    host_label="${host_label//#/##}"
fi
host_run=""
[[ -n "$host_label" ]] && host_run="#[fg=${THEME[info]},bold]@${host_label}"

# --- Window markers ---------------------------------------------------------

window_number="$(custom_number_format '#I' "$window_id_style")"
active_number="$window_number"
inactive_number="$window_number"
if [[ "$window_id_style" == "hide" ]]; then
    active_number="$active_terminal_icon"
    inactive_number="$terminal_icon"
fi
window_name="#W"
[[ "$show_session_in_window" == "1" ]] && window_name="#S:#W"

zoom_marker="#{?window_zoomed_flag,$(cond_esc "#[fg=${THEME[warning]}]")#[bold] 󰊓,}"
ssh_marker="#{?#{==:#{pane_current_command},ssh},$(cond_esc "#[fg=${THEME[info]}]")#[bold] 󰌘,}"
markers="${zoom_marker}${ssh_marker}"

bell_fg="$(cond_esc "#[fg=${THEME[danger]}]")#[bold]"
activity_fg="$(cond_esc "#[fg=${THEME[warning]}]")#[bold]"
plain_fg="$(cond_esc "#[fg=${FG}]")#[nobold]"
number_style="#{?window_bell_flag,${bell_fg},#{?window_activity_flag,${activity_fg},${plain_fg}}}"
name_style="#{?window_bell_flag,${bell_fg},${plain_fg}}"

# Icon-only capsule for mode chips (inside a #{?} branch).
mode_chip() {
    cond_esc "#[fg=$1]#[bg=${BAR}]#[nobold]${CAP_L}#[fg=${CHIP_FG}]#[bg=$1]#[bold]$2 #[fg=$1]#[bg=${BAR}]#[nobold]${CAP_R}"
}
mode_chips="#{?pane_synchronized,$(mode_chip "${THEME[danger]}" "󰌹") ,}#{?pane_in_mode,$(mode_chip "${THEME[warning]}" "󰆏") ,}"

if [[ "$style" == "calm" ]]; then
    tset status-left "\
#[fg=${session_chip_bg},bg=${BAR},bold]${session_icon_fmt} #S\
${host_run:+ $host_run}\
#[fg=${FG},bg=${BAR},nobold] "

    tset window-status-current-format "\
#[fg=${THEME[primary_bright]},bg=${SURF},nobold]▎\
#[fg=${THEME[emphasis]},bold]${active_number} ${window_name}${markers} \
#[fg=${FG},bg=${BAR},nobold]"

    tset window-status-format "\
#[fg=${FG},bg=${BAR},nobold] \
${number_style}${inactive_number}\
#{?${COMPACT},, ${name_style}${window_name}}${markers} \
#[fg=${FG},bg=${BAR},nobold]"
else
    tset status-left "\
#[fg=${session_chip_bg},bg=${BAR},nobold]${CAP_L}\
#[fg=${session_chip_fg},bg=${session_chip_bg},bold]${session_icon_fmt} \
#[fg=${FG},bg=${SURF},bold] #S${host_run:+ $host_run}\
#[fg=${SURF},bg=${BAR},nobold]${CAP_R} "

    tset window-status-current-format "\
#[fg=${THEME[primary_bright]},bg=${BAR},nobold]${CAP_L}\
#[fg=${THEME[on_primary_bright]},bg=${THEME[primary_bright]},bold]${active_number} \
#[fg=${FG},bg=${SURF},nobold] #[fg=${THEME[emphasis]},bold]${window_name}${markers}\
#[fg=${SURF},bg=${BAR},nobold]${CAP_R} "

    # Same cell count as the active capsule, so switching windows shifts nothing.
    tset window-status-format "\
#[fg=${FG},bg=${BAR},nobold]\
#{?window_bell_flag,$(cond_esc "#[fg=${THEME[danger]}]")#[bold], }\
${number_style}${inactive_number}\
#{?${COMPACT},,  ${name_style}${window_name}}${markers}\
#[fg=${FG},bg=${BAR},nobold]  "
fi

tset window-status-separator ""
# The formats carry every colour; tmux's own window styles (3.x defaults:
# current=underscore, activity/bell=reverse) would paint over the capsules.
for _ws in window-status-style window-status-current-style window-status-last-style \
    window-status-activity-style window-status-bell-style; do
    tset "$_ws" default
done

# --- Right side -------------------------------------------------------------

# Comma-separated active widget names, in display order.
ACTIVE_WIDGETS=""
[[ "$show_cwd" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}cwd,"
[[ "$show_git" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}git,"
[[ "$show_wbg" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}wb-git,"
[[ "$show_kubernetes" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}kubernetes,"
[[ "$show_gpg_ssh_agent" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}gpg-ssh,"
[[ "$show_disk" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}disk,"
[[ "$show_cpu_memory" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}cpu,"
[[ "$show_battery_widget" == "1" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}battery,"
[[ "$show_time" == "1" && "$time_format" != "hide" ]] && ACTIVE_WIDGETS="${ACTIVE_WIDGETS}datetime,"
ACTIVE_WIDGETS="${ACTIVE_WIDGETS%,}"

if [[ -z "$ACTIVE_WIDGETS" ]]; then
    tset status-right "$mode_chips"
elif [[ "$use_binary" == true ]]; then
    battery_name_opt=""
    [[ -n "$battery_name" ]] && battery_name_opt="--name $battery_name"
    # #{q:} already shell-escapes the path; quoting it again would keep the
    # backslashes literally.
    tset status-right "${mode_chips}#($BIN_Q status --theme $SELECTED_THEME $transparent_arg \
--style $style \
--compact $COMPACT \
--pane-path #{q:pane_current_path} \
$ACTIVE_WIDGETS \
$battery_name_opt \
--low-threshold $battery_low \
--format $time_format \
--cache-ttl $forge_cache_ttl \
--disk-threshold $disk_threshold)"
else
    # Fallback: assemble from the Bash widget scripts, mirroring the Rust
    # `status` renderer (src/widgets/status.rs) byte for byte.
    flags="--style $style --compact $COMPACT"
    widget_cmds=()
    [[ "$show_cwd" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/cwd.sh $flags #{q:pane_current_path}")
    [[ "$show_git" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/git-status.sh $flags #{q:pane_current_path}")
    [[ "$show_wbg" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/wb-git-status.sh $flags #{q:pane_current_path} $forge_cache_ttl")
    [[ "$show_kubernetes" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/kubernetes.sh $flags")
    [[ "$show_gpg_ssh_agent" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/gpg-ssh-agent.sh $flags")
    [[ "$show_disk" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/disk.sh $flags #{q:pane_current_path} --threshold $disk_threshold")
    [[ "$show_cpu_memory" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/cpu-memory.sh $flags")
    [[ "$show_battery_widget" == "1" ]] && widget_cmds+=("$SCRIPTS_Q/battery-widget.sh $flags ${battery_name:-''} $battery_low")

    right_status=""
    if [[ "$style" == "calm" ]]; then
        # Calm modules carry no gap: join the non-empty ones with the
        # separator in one shell (tmux cannot test #() output for emptiness).
        # The datetime module joins too; tmux applies strftime to the whole
        # option, including this command line. tmux format-expands the
        # command, so literal `#` (theme hex) is doubled.
        printf -v sep_q '%q' "$RENDER_CALM_SEP"
        join_cmd="s=${sep_q//#/##}; o=; for m in"
        for cmd in "${widget_cmds[@]}"; do
            join_cmd+=" \"\$($cmd)\""
        done
        dt="$(datetime_format)"
        if [[ -n "$dt" ]]; then
            printf -v dt_q '%q' "$dt"
            join_cmd+=" ${dt_q//#/##}"
        fi
        join_cmd+='; do [ -n "$m" ] && o="$o${o:+$s}$m"; done; echo "$o"'
        right_status="#($join_cmd)"
    else
        # Capsule widgets end with their own gap; plain concatenation.
        for cmd in "${widget_cmds[@]}"; do
            right_status+="#($cmd)"
        done
        right_status+="$(datetime_format)"
    fi
    tset status-right "${mode_chips}${right_status}#[default]"
fi

unset 'TMUX_CMDS[-1]' # trailing ";"
tmux "${TMUX_CMDS[@]}"

# ---------------------------------------------------------------------------
# Auto-update check (runs in background)
# ---------------------------------------------------------------------------

if [[ "$auto_update" == "1" ]]; then
    ("$SCRIPTS_PATH/auto-update.sh" &)
fi
