<div align="center">

# Flavors Tmux

**A multi-palette tmux theme with Nerd Font icons, semantic colours and optional Git, forge, battery, CPU and Kubernetes widgets.**

[![CI](https://github.com/Jacob-Valor/flavors-tmux/actions/workflows/ci.yml/badge.svg)](https://github.com/Jacob-Valor/flavors-tmux/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/Jacob-Valor/flavors-tmux)](https://github.com/Jacob-Valor/flavors-tmux/releases/latest)

![Palette previews of all 23 built-in themes](screenshots/themes.svg)

<sub>Capsule mock-ups of all 23 built-in themes: each row shows the OS-icon session chip, the active and inactive windows and state-coloured widget capsules in that palette, generated from the theme registry by <code>cargo run --bin codegen -- .</code></sub>

</div>

## Quick start

```tmux
set -g @plugin "Jacob-Valor/flavors-tmux"
set -g @flavors-tmux_theme "tokyonight"
# then press prefix + I to install
```

## Features

- **23 built-in themes** plus your own palettes as JSON files
- **Capsule status line**: every widget is a rounded capsule whose icon chip is coloured by state
- **Git status**: branch, changes, insertions, deletions, untracked files, stashes, conflicts, ahead/behind
- **Forge widget**: GitHub, GitLab and Codeberg pull requests, reviews, issues, bugs and CI status
- **Optional widgets**: battery, CPU and memory, Kubernetes context, current directory, GPG/SSH agent; a low-disk warning is on by default
- **Configurable** style (`capsule` or `calm`), compact width, time format, window number styles, icons and a transparent bar
- **Native Rust binary** for fast widgets, with a pure Bash fallback

## Themes

| Theme | Variant | Theme | Variant |
|---|---|---|---|
| `hard` | dark | `monokai` | dark |
| `medium` | dark | `monokai_nebula` (default) | dark |
| `soft` | dark | `github_light` | light |
| `light` | light | `ayu_dark` | dark |
| `tokyonight` | dark | `ayu_light` | light |
| `catppuccin` | dark | `flexoki_dark` | dark |
| `dracula` | dark | `flexoki_light` | light |
| `nord` | dark | `rose_pine` | dark |
| `github_dark` | dark | `rose_pine_dawn` | light |
| `onedark` | dark | `everforest` | dark |
| `solarized_dark` | dark | `kanagawa` | dark |
| `solarized_light` | light | | |

`hard`, `medium`, `soft` and `light` are the Gruvbox flavors. An unknown theme
name falls back to `monokai_nebula`.

## Requirements

- [tmux](https://github.com/tmux/tmux)
- **Bash 4 or newer.** macOS ships Bash 3.2 as `/bin/bash`; install a current
  one with `brew install bash`. On older Bash the plugin shows an error message
  and leaves the bar unstyled.
- A [Nerd Font](https://www.nerdfonts.com/) in your terminal. Suggested:
  [OpenMono Nerd](https://github.com/anomalyco/openmono), where every icon and
  the round capsule caps are exactly one cell wide.

Optional:

- [Rust/Cargo](https://www.rust-lang.org/): when Cargo is available and the
  native binary is missing or older than the sources, `flavors.tmux` builds it
  with `cargo build --release` in the background. The Bash scripts render the bar
  until the build finishes, then the plugin reloads itself and uses the binary.
  Without Cargo the Bash scripts are used permanently.
- `git` for the Git widget; `gh`, `glab` or `curl` for the forge widget
  (`jq` too when the Bash fallback is used)
- `kubectl`, `ssh-add`, `gpg-connect-agent` for their widgets

## Installation

### TPM

```tmux
set -g @plugin "Jacob-Valor/flavors-tmux"
```

Press your prefix followed by `I` to install.

### Manual

```sh
git clone https://github.com/Jacob-Valor/flavors-tmux ~/.tmux/plugins/flavors-tmux
```

```tmux
run-shell ~/.tmux/plugins/flavors-tmux/flavors.tmux
```

Reload with `tmux source-file ~/.tmux.conf`.

## Options

All options use the `@flavors-tmux_` prefix and are set with `set -g`.
Boolean options take `1` or `0`.

| Option | Default | Values | Description |
|---|---|---|---|
| `theme` | `monokai_nebula` | theme name or custom theme | Colour palette |
| `transparent` | `0` | `0`, `1` | Use the terminal background for the bar |
| `terminal_icon` | `` | any text | Shown instead of the number on inactive windows when `window_id_style` is `hide` |
| `active_terminal_icon` | `` | any text | Shown instead of the number on the active window when `window_id_style` is `hide` |
| `window_id_style` | `hsquare` | `arabic`, `earabic`, `fsquare`, `hsquare`, `dsquare`, `super`, `sub`, `hide` | Window number style |
| `style` | `capsule` | `capsule`, `calm` | `calm` drops the capsules: coloured icons and text on the bar, modules separated by `·` |
| `compact_width` | `110` | columns | Below this client width the bar switches to the compact layout |
| `session_icon` | auto (OS icon) | any text | Overrides the detected OS icon in the session chip |
| `show_session_in_window` | `0` | `0`, `1` | Prefix the active window name with `session:` |
| `status_interval` | `15` | 1–3600 | Seconds between status refreshes |
| `status_left_length` | `80` | integer | tmux `status-left-length` |
| `status_right_length` | `150` | integer | tmux `status-right-length` |
| `show_time` | `1` | `0`, `1` | Time widget |
| `time_format` | `24H` | `24H`, `12H`, `hide` | Time format |
| `show_git` | `1` | `0`, `1` | Git widget |
| `show_wbg` | `1` | `0`, `1` | Forge (GitHub/GitLab/Codeberg) widget |
| `forge_cache_ttl` | `300` | seconds | How long forge results are cached |
| `show_disk` | `1` | `0`, `1` | Low-disk chip |
| `disk_threshold` | `10` | percent | Show the disk chip when free space is below this |
| `show_cpu_memory` | `0` | `0`, `1` | CPU and memory widget |
| `show_battery_widget` | `0` | `0`, `1` | Battery widget |
| `battery_name` | empty (auto) | `[A-Za-z0-9_-]+`, e.g. `BAT0` | Battery device |
| `battery_low_threshold` | `20` | percent | Below this the battery turns red |
| `show_kubernetes` | `0` | `0`, `1` | Kubernetes context widget |
| `show_cwd` | `0` | `0`, `1` | Current directory widget |
| `show_gpg_ssh_agent` | `0` | `0`, `1` | GPG/SSH agent widget |
| `auto_update` | `0` | `0`, `1` | Check for plugin updates in the background |
| `auto_update_interval` | `24` | hours | Time between update checks |
| `auto_update_pull` | `0` | `0`, `1` | Pull updates instead of only notifying |
| `auto_update_branch` | `main` | branch name | Branch to track |

Malformed numbers and unknown style values fall back to the default.

**Removed options:** `separator_style`, `window_status_style` and
`zoom_id_style` no longer exist in Capsule v2 and are ignored; delete them from
your config.

Number styles: `arabic` (`0 1 2`), `earabic` (Eastern Arabic numerals),
`fsquare`/`hsquare`/`dsquare` (filled, hollow, double square icons), `super`
(superscript), `sub` (subscript), `hide`.

> **Security note:** `#` in icon values is escaped to `##`, so an icon can't
> inject tmux formats such as `#(command)`.

### Custom themes

Create `~/.config/flavors-tmux/themes/<name>.json` and set
`@flavors-tmux_theme` to `<name>`. Custom themes take precedence over built-in
ones with the same name.

```json
{
  "background": "#0d1117",
  "foreground": "#c9d1d9",
  "surface": "#161b22",
  "surface_alt": "#0d1117",
  "primary": "#58a6ff",
  "primary_bright": "#79b8ff",
  "on_primary": "#000000",
  "on_primary_bright": "#000000",
  "success": "#3fb950",
  "success_bright": "#56d364",
  "danger": "#f85149",
  "danger_bright": "#ff7b72",
  "warning": "#d29922",
  "info": "#58a6ff",
  "info_bright": "#79b8ff",
  "accent": "#a371f7",
  "accent_bright": "#bc8cff",
  "emphasis": "#e6edf3",
  "muted": "#8b949e",
  "forge_github": "#ffffff",
  "forge_gitlab": "#fc6d26",
  "forge_codeberg": "#fc6d26"
}
```

Every key is optional; missing keys fall back to defaults, and `surface_alt`
defaults to `background`. The Bash fallback reads custom themes only when `jq`
is installed.

## Widgets

### Git

Shown inside Git repositories: the branch (truncated to 25 characters) and
counts for changed ``, inserted ``, deleted ``,
untracked ``, stashed `` and conflicted `󰅘` files, plus
ahead `↑` / behind `↓` counts. The chip is green when clean, yellow with local
changes, stashes or unpushed commits, and red on conflicts or when behind.
Hidden outside repositories and on a detached HEAD.

### Forge (GitHub / GitLab / Codeberg)

Shows open pull requests, review requests, issues and bugs for the current
repository when `gh`, `glab` or a Codeberg token is available, plus the CI
status of the latest run on the current branch (`gh run list` on GitHub,
`glab` pipelines on GitLab): a running or failed icon appears and turns the
chip yellow or red; passing CI shows nothing. Results are cached for
`forge_cache_ttl` seconds.

For Codeberg, export a token
([create one here](https://codeberg.org/user/settings/applications)):

```sh
export FLAVORS_TMUX_CODEBERG_TOKEN="your-token-here"   # CODEBERG_TOKEN also works
```

> **Security note:** a tmux option for the token is intentionally **not
> supported**: tmux global options are readable by any process with access to
> the tmux socket.

### CPU and memory

CPU and memory percentages in one capsule whose chip is green below 50 %,
yellow from 50 % to 79 % and red from 80 % (of the higher value). Works on
Linux (`/proc`) and macOS (`top`, `vm_stat`).

### Battery

Charge with a charging/discharging icon: red below `battery_low_threshold`,
green at 100 %, yellow otherwise. On Linux, `ls /sys/class/power_supply` lists
battery names. Hidden when there is no battery.

### Kubernetes

Current context and namespace via `kubectl`: red for production contexts,
yellow for staging/development, cyan otherwise.

### Current directory

The pane's directory; inside a Git repository it shows `repo-name/current-dir`.

### GPG/SSH agent

The SSH agent with its loaded key count (green with keys, yellow without) and
whether a GPG agent is running. Hidden when neither agent is found.

### Disk

On by default (`show_disk`). Shows a red chip with the free percentage of the
filesystem holding the pane's directory, only when free space drops below
`disk_threshold` percent. Checked at most every 5 minutes per path.

### Auto-update

With `auto_update` set to `1` the plugin checks for updates every
`auto_update_interval` hours and notifies you; with `auto_update_pull` it pulls
them.

> **Security note:** auto-pull only proceeds after verifying that the remote URL
> is the `Jacob-Valor/flavors-tmux` repository, so a swapped remote can't
> inject code.

## Appearance

- **Session chip:** a `primary` capsule with an icon for the detected OS
  (macOS, generic Linux, Ubuntu, Debian, Kali, Arch, Fedora, NixOS, FreeBSD
  or WSL) and the session name. Set `@flavors-tmux_session_icon` to use your
  own icon instead.
- **Remote host:** when tmux runs over SSH, `@host` follows the session name
  in the `info` colour.
- **Prefix:** while the prefix key is pressed the chip turns `warning` and the
  OS icon is swapped for a keyboard icon.
- **Active window:** a `primary_bright` capsule with the window number and
  name.
- **Inactive windows:** plain number and name on the bar, padded to the same
  width as the active capsule so nothing shifts when you switch windows. The
  number turns `warning` on activity; on a bell the number and name turn
  `danger` with a bell icon. Zoomed windows show a zoom marker and windows
  running `ssh` an SSH marker.
- **Widgets:** each widget is a capsule: an icon chip coloured by state
  (`success`, `warning`, `danger`, …) and a label on `surface`. Neutral widgets
  (time, current directory, a forge with nothing to act on) use a quiet
  `surface` chip with a `muted` icon.
- **Mode chips:** icon-only capsules at the start of the right side for
  synchronized panes (`danger`) and copy mode (`warning`).
- **Compact layout:** below `compact_width` columns inactive windows show only
  their number, Git hides the branch name, CPU/memory shows one percentage and
  the forge and current-directory widgets are hidden.
- **Calm style:** `style calm` renders the same information without capsules:
  coloured icons and text directly on the bar, separated by `·`.

## Troubleshooting

- **Boxes or question marks instead of icons:** your terminal font isn't a
  Nerd Font. Install one and select it in the terminal.
- **Colours look wrong or washed out:** enable true colour:
  `set -as terminal-features ',*:RGB'`.
- **Status bar is blank or unstyled:** tmux is running the plugin with Bash
  older than 4 (the macOS default). Install Bash 4+ (`brew install bash`) and
  make sure it comes first in tmux's `PATH`.
- **Cache:** widget and forge caches live in `$XDG_CACHE_HOME/flavors-tmux`,
  or `~/.cache/flavors-tmux` when `XDG_CACHE_HOME` is unset. Deleting the
  directory is safe.

## Contributing

To add a built-in theme:

1. Add `src/themes/<name>.rs` and register it in `src/themes/registry.rs`.
2. Run `cargo run --bin codegen -- .` to regenerate the Bash palette in
   `scripts/themes.sh`, the theme list in `flavors.tmux` and
   `screenshots/themes.svg` (`--check` verifies they are up to date).
3. Every text colour must meet WCAG AA against the background it's drawn on
   (4.5:1, or 3:1 for bold text).

Before opening a pull request:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
bash scripts/test-parity.sh             # Rust and Bash output must match (needs tmux, git, bash >= 4)
bash scripts/check-statusline-pills.sh
```

Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## Inspiration

- [Gruvbox](https://github.com/morhetz/gruvbox)
- [Tokyo Night Tmux](https://github.com/janoamaral/tokyo-night-tmux)

## License

[MIT](LICENSE)
