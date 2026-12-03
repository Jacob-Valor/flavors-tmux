//! Regenerates the Bash theme case block in `scripts/themes.sh`,
//! `VALID_THEMES` in `flavors.tmux`, and the theme gallery
//! `screenshots/themes.svg` from the Rust theme registry.
//!
//! Usage: `codegen <project-root> [--check]`. With `--check`, nothing is
//! written and the exit code is 1 when any file is out of date.

use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::process::exit;

use flavors_tmux::themes;
use flavors_tmux::tmux_renderer::color_hex_string;

const FIELD_NAMES: &[&str] = &[
    "background",
    "foreground",
    "surface",
    "surface_alt",
    "primary",
    "primary_bright",
    "on_primary",
    "on_primary_bright",
    "success",
    "success_bright",
    "danger",
    "danger_bright",
    "warning",
    "info",
    "info_bright",
    "accent",
    "accent_bright",
    "emphasis",
    "muted",
    "forge_github",
    "forge_gitlab",
    "forge_codeberg",
];

fn generate_bash_case_block() -> String {
    let mut result = String::with_capacity(16384);
    result.push_str("    case \"$theme_name\" in\n");
    for &name in themes::NAMES {
        let theme = themes::builtin_by_name(name)
            .unwrap_or_else(|| fail(&format!("theme '{name}' in NAMES is not built in")));
        let _ = writeln!(result, "        {name})");
        for &field in FIELD_NAMES {
            let color = theme
                .lookup(field)
                .unwrap_or_else(|| fail(&format!("unknown theme field '{field}'")));
            let _ = writeln!(
                result,
                "            THEMES[{name}_{field}]=\"{}\"",
                color_hex_string(color)
            );
        }
        result.push_str("            ;;\n");
    }
    result.push_str("    esac\n");
    result
}

fn generate_valid_themes_line() -> String {
    let mut result = String::with_capacity(512);
    result.push_str("VALID_THEMES=(");
    for (i, name) in themes::NAMES.iter().enumerate() {
        if i > 0 {
            result.push(' ');
        }
        let _ = write!(result, "\"{name}\"");
    }
    result.push_str(")\n");
    result
}

/// A coloured run of text inside a gallery mock-up.
type Run = (&'static str, &'static str, bool); // (text, theme field, bold)

/// One element of the Capsule v2 status-bar mock-up.
enum Item {
    /// Rounded capsule: chip (`chip` fill, `glyph` in `chip_fg`) + label on `surface`.
    Capsule {
        chip: &'static str,
        chip_fg: &'static str,
        glyph: &'static str,
        label: &'static [Run],
    },
    /// Plain runs on the bar colour (inactive windows).
    Plain(&'static [Run]),
    /// Empty cells on the bar colour.
    Gap(usize),
}

const GALLERY_WIDTH: usize = 960;
const CELL_W: usize = 8;
const BAR_H: usize = 22;
const ROW_GAP: usize = 8;
const PAD: usize = 8;

fn hex(theme: &flavors_tmux::core::Theme, field: &str) -> String {
    let color = theme
        .lookup(field)
        .unwrap_or_else(|| fail(&format!("unknown theme field '{field}'")));
    color_hex_string(color)
}

fn runs_cells(runs: &[Run]) -> usize {
    runs.iter().map(|(t, ..)| t.chars().count()).sum()
}

/// Cells: left cap + glyph + pad + lead space + label + right cap.
fn item_cells(item: &Item) -> usize {
    match item {
        Item::Capsule { label, .. } => 4 + runs_cells(label) + 1,
        Item::Plain(runs) => runs_cells(runs),
        Item::Gap(n) => *n,
    }
}

fn write_runs(out: &mut String, runs: &[Run], mut x: usize, y: usize, theme: &flavors_tmux::core::Theme) {
    for &(text, field, bold) in runs {
        let width = text.chars().count() * CELL_W;
        if !text.trim().is_empty() {
            let weight = if bold { " font-weight=\"bold\"" } else { "" };
            let _ = writeln!(
                out,
                "  <text x=\"{x}\" y=\"{}\" fill=\"{}\" textLength=\"{width}\" lengthAdjust=\"spacingAndGlyphs\"{weight}>{}</text>",
                y + 15,
                hex(theme, field),
                text.replace(' ', "\u{a0}"),
            );
        }
        x += width;
    }
}

fn write_items(out: &mut String, items: &[Item], mut x: usize, y: usize, theme: &flavors_tmux::core::Theme) {
    let (rx, ry) = (CELL_W, BAR_H / 2); // a round cap fills one cell at full height
    for item in items {
        let w = item_cells(item) * CELL_W;
        match item {
            Item::Capsule { chip, chip_fg, glyph, label } => {
                let surface = hex(theme, "surface");
                let _ = writeln!(
                    out,
                    "  <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{BAR_H}\" rx=\"{rx}\" ry=\"{ry}\" fill=\"{surface}\"/>"
                );
                if *chip != "surface" {
                    // Rounded chip over the first three cells, squared off where the label starts.
                    let _ = writeln!(
                        out,
                        "  <rect x=\"{x}\" y=\"{y}\" width=\"{}\" height=\"{BAR_H}\" rx=\"{rx}\" ry=\"{ry}\" fill=\"{}\"/>\n  <rect x=\"{}\" y=\"{y}\" width=\"{CELL_W}\" height=\"{BAR_H}\" fill=\"{surface}\"/>",
                        4 * CELL_W,
                        hex(theme, chip),
                        x + 3 * CELL_W,
                    );
                }
                let _ = writeln!(
                    out,
                    "  <text x=\"{}\" y=\"{}\" fill=\"{}\" text-anchor=\"middle\" font-weight=\"bold\">{glyph}</text>",
                    x + 3 * CELL_W / 2,
                    y + 15,
                    hex(theme, chip_fg),
                );
                write_runs(out, label, x + 4 * CELL_W, y, theme);
            }
            Item::Plain(runs) => write_runs(out, runs, x, y, theme),
            Item::Gap(_) => {}
        }
        x += w;
    }
}

/// Capsule v2 mock-up per built-in theme, using the same semantic fields as
/// the real status line (plain glyph stand-ins, so it renders without a Nerd Font).
fn generate_gallery_svg() -> String {
    let left = [
        Item::Gap(1),
        Item::Capsule { chip: "primary", chip_fg: "on_primary", glyph: "●", label: &[("work", "foreground", true)] },
        Item::Gap(1),
        Item::Capsule { chip: "primary_bright", chip_fg: "on_primary_bright", glyph: "1", label: &[("nvim", "emphasis", true)] },
        Item::Gap(1),
        Item::Plain(&[(" 2  zsh ", "foreground", false)]),
        Item::Gap(1),
        Item::Plain(&[(" 3  logs ", "foreground", false)]),
    ];
    let right = [
        Item::Capsule {
            chip: "warning",
            chip_fg: "background",
            glyph: "±",
            label: &[
                ("feat/login", "foreground", true),
                (" ~3", "warning", true),
                (" +41", "success", true),
                (" -12", "danger", true),
                (" ↑2", "info_bright", true),
            ],
        },
        Item::Gap(1),
        Item::Capsule {
            chip: "accent",
            chip_fg: "background",
            glyph: "⇄",
            label: &[("2", "foreground", false), (" ◎ 1", "accent", true)],
        },
        Item::Gap(1),
        Item::Capsule {
            chip: "warning",
            chip_fg: "background",
            glyph: "▤",
            label: &[("42%", "foreground", false), (" · ", "muted", true), ("63%", "foreground", false)],
        },
        Item::Gap(1),
        Item::Capsule { chip: "surface", chip_fg: "muted", glyph: "◷", label: &[("18:30", "emphasis", true)] },
    ];
    let right_width: usize = right.iter().map(item_cells).sum::<usize>() * CELL_W;
    let name_x = PAD + 40 * CELL_W;

    let height = PAD * 2 + themes::NAMES.len() * (BAR_H + ROW_GAP) - ROW_GAP;
    let mut out = String::with_capacity(96 * 1024);
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{GALLERY_WIDTH}\" height=\"{height}\" viewBox=\"0 0 {GALLERY_WIDTH} {height}\" font-family=\"ui-monospace, SFMono-Regular, Menlo, Consolas, monospace\" font-size=\"13\">"
    );
    // XML comments must not contain "--", so name the generator by path.
    out.push_str("  <!-- Generated by src/bin/codegen.rs; do not edit. -->\n");
    for (row, &name) in themes::NAMES.iter().enumerate() {
        let theme = themes::builtin_by_name(name)
            .unwrap_or_else(|| fail(&format!("theme '{name}' in NAMES is not built in")));
        let y = PAD + row * (BAR_H + ROW_GAP);
        let _ = writeln!(
            out,
            "  <rect x=\"0\" y=\"{y}\" width=\"{GALLERY_WIDTH}\" height=\"{BAR_H}\" rx=\"4\" fill=\"{}\"/>",
            hex(&theme, "background")
        );
        write_items(&mut out, &left, PAD, y, &theme);
        let _ = writeln!(
            out,
            "  <text x=\"{name_x}\" y=\"{}\" fill=\"{}\" font-style=\"italic\">{name}</text>",
            y + 15,
            hex(&theme, "muted")
        );
        write_items(&mut out, &right, GALLERY_WIDTH - PAD - right_width, y, &theme);
    }
    out.push_str("</svg>\n");
    out
}

fn replace_between_markers(
    content: &str,
    begin_marker: &str,
    end_marker: &str,
    replacement: &str,
) -> Option<String> {
    let begin_idx = content.find(begin_marker)?;
    let after_begin = begin_idx + begin_marker.len();
    let end_idx = after_begin + content[after_begin..].find(end_marker)?;

    let mut result = String::with_capacity(content.len() + replacement.len());
    result.push_str(&content[..after_begin]);
    result.push('\n');
    result.push_str(replacement);
    result.push_str(&content[end_idx..]);
    Some(result)
}

fn fail(message: &str) -> ! {
    eprintln!("codegen: {message}");
    exit(1);
}

fn sync_contents(path: &Path, content: &str, updated: &str, check: bool) -> bool {
    if updated == content {
        return true;
    }
    if check {
        eprintln!("codegen: {} is out of date", path.display());
        return false;
    }
    if let Err(err) = fs::write(path, updated) {
        fail(&format!("cannot write {}: {err}", path.display()));
    }
    println!("Updated {}", path.display());
    true
}

/// Returns `true` when the file is (or, without `check`, now is) up to date.
fn sync_file(path: &Path, begin: &str, end: &str, replacement: &str, check: bool) -> bool {
    let content = fs::read_to_string(path)
        .unwrap_or_else(|err| fail(&format!("cannot read {}: {err}", path.display())));
    let updated = replace_between_markers(&content, begin, end, replacement)
        .unwrap_or_else(|| fail(&format!("markers {begin}/{end} missing in {}", path.display())));
    sync_contents(path, &content, &updated, check)
}

/// Whole-file variant of [`sync_file`]; a missing file counts as out of date.
fn sync_whole_file(path: &Path, updated: &str, check: bool) -> bool {
    let content = fs::read_to_string(path).unwrap_or_default();
    sync_contents(path, &content, updated, check)
}

fn main() {
    let mut root = None;
    let mut check = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--check" => check = true,
            _ if root.is_none() => root = Some(arg),
            _ => fail("usage: codegen <project-root> [--check]"),
        }
    }
    let Some(root) = root else {
        fail("usage: codegen <project-root> [--check]");
    };
    let root = Path::new(&root);

    let themes_ok = sync_file(
        &root.join("scripts/themes.sh"),
        "# BEGIN_CODEGEN_CASE_BLOCK",
        "# END_CODEGEN_CASE_BLOCK",
        &generate_bash_case_block(),
        check,
    );
    let flavors_ok = sync_file(
        &root.join("flavors.tmux"),
        "# BEGIN_CODEGEN_VALID_THEMES",
        "# END_CODEGEN_VALID_THEMES",
        &generate_valid_themes_line(),
        check,
    );
    let gallery_ok = sync_whole_file(
        &root.join("screenshots/themes.svg"),
        &generate_gallery_svg(),
        check,
    );
    if !(themes_ok && flavors_ok && gallery_ok) {
        exit(1);
    }
}
