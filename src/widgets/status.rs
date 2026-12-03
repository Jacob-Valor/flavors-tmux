use std::thread;

use crate::cli::args::TimeFormat;
use crate::core::Theme;
use crate::tmux_renderer::{push_gap, render_module, Module, Style, ThemeHex};
use crate::widgets;

/// Shared config passed to widget rendering functions.
#[derive(Clone, Copy)]
pub struct WidgetConfig<'a> {
    pub theme: Theme,
    pub transparent: bool,
    pub pane_path: &'a str,
    pub battery_name: Option<&'a str>,
    pub low_threshold: u8,
    pub time_format: TimeFormat,
    pub cache_ttl: u64,
    pub style: Style,
    pub compact: bool,
    pub disk_threshold: u8,
}

/// Widgets that block on subprocesses (git, forge CLIs) render on their own
/// threads; everything else is a cache read + format and runs inline.
const BLOCKING: [&str; 2] = ["git", "wb-git"];

fn build_module(cfg: &WidgetConfig<'_>, name: &str) -> Option<Module> {
    let theme = cfg.theme;
    match name {
        "cwd" => widgets::cwd::module(theme, cfg.pane_path, cfg.compact),
        "git" => widgets::git_status::module(theme, cfg.pane_path, cfg.compact),
        "wb-git" => widgets::wb_git_status::module(theme, cfg.pane_path, cfg.cache_ttl, cfg.compact),
        "kubernetes" => widgets::kubernetes::module(theme),
        "gpg-ssh" => widgets::gpg_ssh_agent::module(theme),
        "disk" => widgets::disk::module(theme, cfg.pane_path, cfg.disk_threshold),
        "cpu" => widgets::cpu_memory::module(theme, cfg.compact),
        "battery" => widgets::battery::module(theme, cfg.battery_name, cfg.low_threshold),
        "datetime" => widgets::datetime::module(theme, cfg.time_format),
        _ => None,
    }
}

/// Output of a single widget subcommand: the module followed by its gap
/// (capsule), or the module alone (calm); empty when there is nothing to show.
pub fn run_widget(cfg: WidgetConfig<'_>, name: &str) -> String {
    let Some(module) = build_module(&cfg, name) else {
        return String::new();
    };
    let hex = ThemeHex::new(cfg.theme, cfg.transparent);
    let mut out = String::with_capacity(512);
    render_module(&mut out, &hex, cfg.style, &module);
    if cfg.style == Style::Capsule {
        push_gap(&mut out, &hex, cfg.style);
    }
    out
}

/// Assemble the full tmux status-right string from the requested widgets,
/// in order, followed by `#[default]`.
pub fn run(cfg: WidgetConfig<'_>, show_names: &[&str]) -> String {
    // Position-indexed so parallel results land in their requested slot.
    let mut modules: Vec<Option<Module>> = vec![None; show_names.len()];

    thread::scope(|scope| {
        let cfg = &cfg;
        let handles: Vec<_> = show_names
            .iter()
            .enumerate()
            .filter(|(_, name)| BLOCKING.contains(name))
            .map(|(slot, &name)| (slot, scope.spawn(move || build_module(cfg, name))))
            .collect();

        for (slot, &name) in show_names.iter().enumerate() {
            if !BLOCKING.contains(&name) {
                modules[slot] = build_module(cfg, name);
            }
        }
        for (slot, handle) in handles {
            modules[slot] = handle.join().ok().flatten();
        }
    });

    let hex = ThemeHex::new(cfg.theme, cfg.transparent);
    let mut out = String::with_capacity(2048);
    for (i, module) in modules.iter().flatten().enumerate() {
        // Capsules carry their gap after every module; the calm separator
        // only sits between modules.
        if cfg.style == Style::Calm && i > 0 {
            push_gap(&mut out, &hex, cfg.style);
        }
        render_module(&mut out, &hex, cfg.style, module);
        if cfg.style == Style::Capsule {
            push_gap(&mut out, &hex, cfg.style);
        }
    }
    out.push_str("#[default]");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;

    fn cfg(style: Style) -> WidgetConfig<'static> {
        WidgetConfig {
            theme: themes::HARD,
            transparent: false,
            pane_path: env!("CARGO_MANIFEST_DIR"),
            battery_name: None,
            low_threshold: 20,
            time_format: TimeFormat::H24,
            cache_ttl: 300,
            style,
            compact: false,
            disk_threshold: 10,
        }
    }

    #[test]
    fn unknown_or_empty_widget_lists_render_only_the_reset() {
        assert_eq!("#[default]", run(cfg(Style::Capsule), &[]));
        assert_eq!("#[default]", run(cfg(Style::Calm), &["nonexistent", "also-fake"]));
    }

    #[test]
    fn capsule_status_is_widget_outputs_then_default() {
        let c = cfg(Style::Capsule);
        let cwd = run_widget(c, "cwd");
        assert!(cwd.ends_with("\u{E0B4} "), "{cwd}");
        assert_eq!(format!("{cwd}{cwd}#[default]"), run(c, &["cwd", "cwd"]));
    }

    #[test]
    fn calm_status_separates_modules_without_trailing_separator() {
        let c = cfg(Style::Calm);
        let cwd = run_widget(c, "cwd");
        assert!(!cwd.is_empty());
        let out = run(c, &["cwd", "cwd"]);
        let hex = ThemeHex::new(themes::HARD, false);
        let mut sep = String::new();
        push_gap(&mut sep, &hex, Style::Calm);
        assert_eq!(format!("{cwd}{sep}{cwd}#[default]"), out);
    }
}
