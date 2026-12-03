#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/.."
. "${ROOT_DIR}/scripts/themes.sh" || {
    echo "Error: Failed to source themes.sh" >&2
    exit 1
}
. "${ROOT_DIR}/scripts/render.sh"
parse_render_args "$@"
set -- "${POSITIONAL[@]}"

# Usage: battery-widget.sh [battery_name] [low_threshold] [--style capsule|calm] [--compact 0|1]
# Gated by @flavors-tmux_show_battery_widget in flavors.tmux, which also
# passes the validated options so no tmux round-trips happen per refresh.
OS_NAME="$(uname -s)"
BATTERY_NAME="${1:-}"
BATTERY_LOW="${2:-20}"
if [[ ! "$BATTERY_LOW" =~ ^[0-9]+$ ]]; then
    BATTERY_LOW=20
fi

DISCHARGING_ICONS=("󰁺" "󰁻" "󰁼" "󰁽" "󰁾" "󰁿" "󰂀" "󰂁" "󰂂" "󰁹")
CHARGING_ICONS=("󰢜" "󰂆" "󰂇" "󰂈" "󰢝" "󰂉" "󰢞" "󰂊" "󰂋" "󰂅")
NOT_CHARGING_ICON="󰚥"
NO_BATTERY_ICON="󱉝"

case "$OS_NAME" in
    Darwin*)    default_battery_name="InternalBattery-0" ;;
    Linux*)     default_battery_name="BAT0" ;;
    *)          default_battery_name="BAT0" ;;
esac
BATTERY_NAME="${BATTERY_NAME:-$default_battery_name}"

battery_exists() {
    case "$OS_NAME" in
        Darwin*)
            pmset -g batt | grep -q "$BATTERY_NAME"
            ;;
        Linux*)
            [[ -d "/sys/class/power_supply/$BATTERY_NAME" ]]
            ;;
        CYGWIN*|MINGW*|MSYS*|Windows_NT*)
            WMIC PATH Win32_Battery Get EstimatedChargeRemaining 2>/dev/null | grep -q "EstimatedChargeRemaining"
            ;;
        *)
            return 1
            ;;
    esac
}

if ! battery_exists; then
    exit 0
fi

get_battery_stats() {
  local battery_name=$1
  local battery_status=""
  local battery_percentage=""

  case "$OS_NAME" in
  "Darwin")
    local pmstat
    pmstat=$(pmset -g batt | grep "$battery_name")
    battery_status=$(echo "$pmstat" | awk '{print $4}' | sed 's/[^a-zA-Z]*//g')
    battery_percentage=$(echo "$pmstat" | awk '{print $3}' | sed 's/[^0-9]*//g')
    ;;
  "Linux")
    if [[ -f "/sys/class/power_supply/${battery_name}/status" && -f "/sys/class/power_supply/${battery_name}/capacity" ]]; then
      battery_status=$(<"/sys/class/power_supply/${battery_name}/status")
      battery_percentage=$(<"/sys/class/power_supply/${battery_name}/capacity")
    else
      battery_status="Unknown"
      battery_percentage="0"
    fi
    ;;
  "CYGWIN" | "MINGW" | "MSYS" | "Windows_NT")
    battery_percentage=$(WMIC PATH Win32_Battery Get EstimatedChargeRemaining | grep -Eo '[0-9]+')
    [[ -n $battery_percentage ]] && battery_status="Discharging" || battery_status="Unknown"
    ;;
  *)
    battery_status="UnsupportedOS"
    battery_percentage=0
    ;;
  esac

  echo "$battery_status $battery_percentage"
}

read -r BATTERY_STATUS BATTERY_PERCENTAGE < <(get_battery_stats "$BATTERY_NAME") || true

if ! [[ $BATTERY_PERCENTAGE =~ ^[0-9]+$ ]]; then
  BATTERY_PERCENTAGE=0
fi

BATTERY_ICON_INDEX=$((BATTERY_PERCENTAGE / 10))
if [[ $BATTERY_ICON_INDEX -gt 9 ]]; then
  BATTERY_ICON_INDEX=9
fi

case "$BATTERY_STATUS" in
"Charging" | "Charged" | "charging")
  ICON="${CHARGING_ICONS[$BATTERY_ICON_INDEX]}"
  ;;
"Discharging" | "discharging")
  ICON="${DISCHARGING_ICONS[$BATTERY_ICON_INDEX]}"
  ;;
"Full" | "charged" | "full" | "AC")
  ICON="$NOT_CHARGING_ICON"
  ;;
*)
  ICON="$NO_BATTERY_ICON"
  ;;
esac

if [[ "$BATTERY_PERCENTAGE" -lt "$BATTERY_LOW" ]]; then
    color="${THEME[danger]}"
elif [[ "$BATTERY_PERCENTAGE" -ge 100 ]]; then
    color="${THEME[success]}"
else
    color="${THEME[warning]}"
fi

printf '%s%s\n' "$(render_module "$STYLE" "$color" "$CHIP_FG" "$ICON" "$(run_plain "${THEME[foreground]}" "${BATTERY_PERCENTAGE}%")")" "$(render_gap "$STYLE")"
