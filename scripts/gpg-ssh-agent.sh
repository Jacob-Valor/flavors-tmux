#!/usr/bin/env bash
# Usage: gpg-ssh-agent.sh [--style capsule|calm] [--compact 0|1]
# SSH agent key count (chip success with keys, warning with none) plus a
# GPG-agent marker; GPG agent alone renders a success chip with no label.

SHOW_WIDGET=$(tmux show-option -gv @flavors-tmux_show_gpg_ssh_agent 2>/dev/null || echo 0)
if [ "$SHOW_WIDGET" == "0" ]; then
  exit 0
fi

CURRENT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$CURRENT_DIR/themes.sh"
source "$CURRENT_DIR/render.sh"
parse_render_args "$@"

# SSH agent: exit 0 = keys listed; 1 = agent running with no identities; 2 = no agent.
ssh_keys=""
if [[ -n "${SSH_AUTH_SOCK:-}" ]]; then
    ssh_rc=0
    ssh_output=$(ssh-add -l 2>/dev/null) || ssh_rc=$?
    case $ssh_rc in
        0) ssh_keys=$(grep -c . <<<"$ssh_output") ;;
        1) ssh_keys=0 ;;
    esac
fi

gpg=0
if command -v gpg-connect-agent &>/dev/null && gpg-connect-agent --quiet /bye &>/dev/null; then
    gpg=1
fi

FG=${THEME[foreground]}
if [[ -n "$ssh_keys" ]]; then
    chip=${THEME[warning]}
    [[ "$ssh_keys" -gt 0 ]] && chip=${THEME[success]}
    label=$(run_plain "$FG" "$ssh_keys")
    [[ $gpg == 1 ]] && label+=$(run_plain "$FG" " ")
    module=$(render_module "$STYLE" "$chip" "$CHIP_FG" "" "$label")
elif [[ $gpg == 1 ]]; then
    module=$(render_module "$STYLE" "${THEME[success]}" "$CHIP_FG" "" "")
else
    exit 0
fi
printf '%s%s\n' "$module" "$(render_gap "$STYLE")"
