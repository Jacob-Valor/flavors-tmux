# flavors-tmux — agent instructions

## Build & test
- `cargo build` — build debug binary → `target/debug/flavors_tmux`
- `cargo build --release` — build release binary → `target/release/flavors_tmux`; `scripts/build-binary.sh` (used by the parity/pill/perf scripts) runs it and prints the path
- `cargo test` — run all tests
- `cargo clippy --all-targets -- -D warnings` — lint, warnings are errors
- `cargo run` — run the binary
- `cargo run --bin codegen -- .` — regenerate the Bash theme case block, VALID_THEMES and the `screenshots/themes.svg` gallery; `-- . --check` only verifies they are up to date (exit 1 if stale)
- CI: shellcheck → clippy → `cargo test` → codegen `--check` → `cargo build --release` → parity/pill/perf scripts
- Rust edition 2021, uses serde + serde_json for custom theme JSON

## Dual Bash/Rust execution
- `flavors.tmux` requires bash >= 4 (macOS: `brew install bash`).
- If Cargo is installed and `target/release/flavors_tmux` is missing or older than `src/`, `Cargo.toml` or `Cargo.lock`, `flavors.tmux` rebuilds it in the background and re-runs itself when done; meanwhile the Bash fallback renders.
- Binary present → Rust CLI handles widgets (`src/widgets/*.rs`), else Bash fallback (`scripts/*.sh`).
- **Widget output format MUST match** between Rust and Bash implementations (`scripts/test-parity.sh`).

## Module / renderer architecture (Capsule v2)
- `src/tmux_renderer.rs` owns the rendering: a widget builds a `Module` (`chip`: `Chip::Color(c)` or `Chip::Quiet`; `icon`; `label`: `Vec<Run>` of `Run::bold` / `Run::plain` coloured text) and `render_module` turns it into tmux format for the active `Style` (`capsule` or `calm`).
- `scripts/render.sh` mirrors it byte for byte for the Bash fallback (`render_module`, `render_quiet`, `run_bold` / `run_plain`, `render_gap`, plus `parse_render_args` for `--style` / `--compact`).
- Per-widget output = module + gap (`" "` in capsule style, nothing in calm), or nothing when the widget has nothing to show. `status` concatenates widget outputs and appends `#[default]`; in calm style modules are joined by a `muted` ` · ` separator instead.
- `src/widgets/status_entries.rs` and `src/core/widget.rs` are gone; don't reintroduce a per-widget segment wrapper.

## Adding a theme

### Built-in theme (2 places + run codegen)
1. `src/themes/<name>.rs` — Rust theme definition + import/export in `src/themes/registry.rs`
2. Run `cargo run --bin codegen -- .` — auto-generates the Bash case block in `scripts/themes.sh`, `VALID_THEMES` in `flavors.tmux` and `screenshots/themes.svg`

### Custom user theme (JSON, no code changes)
Create `~/.config/flavors-tmux/themes/<name>.json` with any subset of the 22 theme fields. Missing keys fall back to defaults. Rust `by_name()` checks custom themes first; Bash `load_theme()` checks via `jq` if available. No registry edits needed.

## Color contrast requirements
- All foreground-on-background pairs must meet **WCAG AA** (≥4.5:1 for normal text, ≥3:1 for bold/large text)
- Run a contrast checker when modifying theme color values
- **`surface_alt` is always identical to `background`** in every theme — never use it as a text foreground; use `muted` for secondary text and `emphasis` for high-contrast text
- Light themes need **darker** foreground colors to pass contrast — test against the theme's specific background hex

## Color usage
Every rendered fg/bg pair (derive from `flavors.tmux`, `src/tmux_renderer.rs`, `src/widgets/*.rs` and `scripts/render.sh`; update when changing any). "BAR" is `background`, or the literal `default` with `@flavors-tmux_transparent 1`.

| Foreground | Background | Where |
|---|---|---|
| background | primary, success, warning, danger, accent, info | chip glyph of coloured capsules (widget state chips, mode chips, prefix session chip). Always the opaque `background` hex, even when transparent |
| on_primary | primary | session chip glyph |
| on_primary_bright | primary_bright | active window chip (window number / icon) |
| muted | surface | quiet chip glyph (time, cwd, forge with nothing to act on) |
| foreground / emphasis | surface | capsule labels (branch, session name, active window name in `emphasis`, time in `emphasis`, cwd, percentages, kubernetes context) |
| success, warning, danger, danger_bright, info_bright, accent, muted, info | surface | bold counts in labels (git changed/insertions/deletions/untracked/stash/conflicts/ahead/behind, forge reviews/bugs/CI, mem icon, remote `@host`, zoom/ssh markers) |
| foreground | background | inactive window number and name |
| warning / danger | background | inactive window with activity (number) / bell (bell icon, number, name) |
| chip colour / muted | background | calm style icons; `muted` ` · ` separator |
| emphasis | surface_alt | tmux command prompt |
| emphasis / muted | background | active / inactive pane border |

Unused colors: `success_bright`, `forge_github`, `forge_gitlab`, `forge_codeberg` are theme fields (mapped in `ThemeHex`) but no widget or tmux style renders them.

## Conventions
- All tmux options use prefix `@flavors-tmux_`
- Themes define colors by semantic meaning (success, danger, primary, etc.), not color names
- Requires a Nerd Font for icon rendering and bash >= 4
- Rust module: `src/lib.rs` is the library entrypoint, `src/main.rs` is the CLI entrypoint
- All foreground color changes must be synced between Rust (`src/themes/*.rs`) and Bash (`scripts/themes.sh`)
