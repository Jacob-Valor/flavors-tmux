use std::process::Command;

use crate::core::cache::{cached_or_compute, canonical_key, scoped_cache_path};
use crate::core::Theme;
use crate::tmux_renderer::{Chip, Module, Run};

/// Free space changes slowly; one `df` per path every five minutes.
const DISK_CACHE_TTL_SECS: u64 = 300;

/// Free % from `df -Pk` output: available * 100 / size (columns 4 and 2 of
/// the single data line), rounded down.
fn parse_df_free_percent(stdout: &str) -> Option<u8> {
    let mut cols = stdout.lines().nth(1)?.split_whitespace();
    let size: u64 = cols.nth(1)?.parse().ok()?;
    let available: u64 = cols.nth(1)?.parse().ok()?;
    (size > 0).then(|| (available * 100 / size).min(100) as u8)
}

fn df_free_percent(path: &str) -> String {
    Command::new("df")
        .args(["-Pk", path])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| parse_df_free_percent(&String::from_utf8_lossy(&o.stdout)))
        .map(|free| free.to_string())
        .unwrap_or_default()
}

/// Free % of the filesystem holding `path`, cached per canonical path. A
/// failed `df` caches an empty entry so it is not retried every render.
fn free_percent(path: &str) -> Option<u8> {
    let key = canonical_key(path);
    let cache_path = scoped_cache_path("disk", Some(&key));
    cached_or_compute(&cache_path, DISK_CACHE_TTL_SECS, || df_free_percent(&key))
        .trim()
        .parse()
        .ok()
}

/// Danger capsule with the free %, only while it is below `threshold`.
pub(crate) fn module(theme: Theme, path: &str, threshold: u8) -> Option<Module> {
    build(theme, free_percent(path)?, threshold)
}

fn build(theme: Theme, free: u8, threshold: u8) -> Option<Module> {
    (free < threshold).then(|| Module {
        chip: Chip::Color(theme.danger),
        icon: "\u{F0A0}",
        label: vec![Run::bold(theme.foreground, format!("{free}%"))],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;
    use crate::tmux_renderer::{render_module, Style, ThemeHex};

    #[test]
    fn parses_free_percent_from_df_posix_output() {
        let out = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                   /dev/disk3s1 1000000 930000 70001 94% /\n";
        assert_eq!(Some(7), parse_df_free_percent(out));
        assert_eq!(None, parse_df_free_percent("Filesystem\n"));
        assert_eq!(None, parse_df_free_percent("h\n/dev/x 0 0 0 0% /\n"));
    }

    #[test]
    fn renders_only_below_threshold() {
        let hex = ThemeHex::new(themes::HARD, false);
        let mut out = String::new();
        render_module(&mut out, &hex, Style::Capsule, &build(themes::HARD, 7, 10).unwrap());
        assert_eq!(
            "#[fg=#fb4934,bg=#1b1b1b,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#fb4934,bold]\u{F0A0} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,bold]7%\
             #[fg=#282828,bg=#1b1b1b,nobold]\u{E0B4}",
            out
        );
        assert_eq!(None, build(themes::HARD, 10, 10));
        assert_eq!(None, module(themes::HARD, ".", 0));
    }
}
