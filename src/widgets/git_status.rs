use std::path::Path;

use crate::core::cache::{canonical_key, read_fresh_cache, scoped_cache_path, write_cache};
use crate::core::util::{
    escape_hash, parse_porcelain_v2, run_git_command, trim_branch_name, ParsedStatusV2,
};
use crate::core::{Color, Theme};
use crate::tmux_renderer::{Chip, Module, Run};

const BRANCH_ICON: &str = "\u{F418}";

fn get_porcelain_v2_raw(repo_path: &str) -> String {
    let stdout = match run_git_command(
        &[
            "git",
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "--branch",
            "--show-stash",
        ],
        Some(Path::new(repo_path)),
    ) {
        Ok(out) => out,
        Err(_) => match run_git_command(
            &[
                "git",
                "--no-optional-locks",
                "status",
                "--porcelain=v2",
                "--branch",
            ],
            Some(Path::new(repo_path)),
        ) {
            Ok(out) => out,
            Err(_) => return String::new(),
        },
    };

    String::from_utf8(stdout).unwrap_or_default()
}

// Same idea as the diff-stat cache below: a cache hit costs zero subprocess
// spawns. Branch name / ahead-behind / stash count can lag up to this TTL
// after a checkout, commit, fetch, or stash push — bounded and consistent
// with the tradeoff already accepted for diff stats.
const STATUS_CACHE_TTL_SECS: u64 = 2;

/// Fetch + parse the porcelain status for `repo_path` through the on-disk
/// cache (keyed by the canonical repo path).
pub(crate) fn get_porcelain_v2(repo_path: &str) -> ParsedStatusV2 {
    let cache_path = scoped_cache_path("porcelain", Some(&canonical_key(repo_path)));
    if let Some(cached) = read_fresh_cache(&cache_path, STATUS_CACHE_TTL_SECS) {
        return parse_porcelain_v2(&cached);
    }
    let stdout_str = get_porcelain_v2_raw(repo_path);
    write_cache(&cache_path, &stdout_str);
    parse_porcelain_v2(&stdout_str)
}

fn get_diff_stats(repo_path: &str) -> (usize, usize) {
    let stdout = match run_git_command(
        &["git", "--no-optional-locks", "diff", "--numstat", "HEAD"],
        Some(Path::new(repo_path)),
    ) {
        Ok(out) => out,
        Err(_) => return (0, 0),
    };

    let text = String::from_utf8(stdout).unwrap_or_default();
    let mut insertions = 0usize;
    let mut deletions = 0usize;

    for line in text.lines() {
        let mut it = line.split('\t');
        let ins_str = it.next().unwrap_or("");
        let del_str = it.next().unwrap_or("");
        if ins_str.is_empty() || del_str.is_empty() {
            continue;
        }
        insertions += ins_str.parse::<usize>().unwrap_or(0);
        deletions += del_str.parse::<usize>().unwrap_or(0);
    }

    (insertions, deletions)
}

// Short enough that edits to tracked files (or a new commit) during an
// active session show up within one or two statusline redraws, long enough
// that a cache hit costs zero subprocess spawns instead of one.
//
// The cache key is deliberately just the file's mtime age, not HEAD: reading
// HEAD used to cost its own `git rev-parse` spawn on every single render,
// even on a cache hit, which defeated half the point of caching. The
// tradeoff is that a commit landing inside the TTL window can show
// pre-commit insertion/deletion counts for up to DIFF_CACHE_TTL_SECS —
// bounded and imperceptible at this TTL, same tradeoff already accepted for
// working-tree edits.
const DIFF_CACHE_TTL_SECS: u64 = 2;

fn get_diff_stats_cached(repo_path: &str) -> (usize, usize) {
    let cache_path = scoped_cache_path("diff", Some(&canonical_key(repo_path)));
    if let Some(content) = read_fresh_cache(&cache_path, DIFF_CACHE_TTL_SECS) {
        if let Some((ins, del)) = content.split_once(' ') {
            if let (Ok(ins), Ok(del)) = (ins.parse(), del.parse()) {
                return (ins, del);
            }
        }
    }
    let stats = get_diff_stats(repo_path);
    write_cache(&cache_path, &format!("{} {}", stats.0, stats.1));
    stats
}

/// Git module for `repo_path`: nothing outside a repository or on a
/// detached HEAD. Diff stats are only fetched when the tree has changes.
pub(crate) fn module(theme: Theme, repo_path: &str, compact: bool) -> Option<Module> {
    let status = get_porcelain_v2(repo_path);
    let branch = status
        .branch
        .as_deref()
        .filter(|b| !b.is_empty() && *b != "HEAD")?;
    let (insertions, deletions) = if status.changed > 0 {
        get_diff_stats_cached(repo_path)
    } else {
        (0, 0)
    };
    Some(build(theme, branch, &status, insertions, deletions, compact))
}

fn build(
    theme: Theme,
    branch: &str,
    status: &ParsedStatusV2,
    insertions: usize,
    deletions: usize,
    compact: bool,
) -> Module {
    let chip = if status.conflicts > 0 || status.behind > 0 {
        theme.danger
    } else if status.changed > 0 || status.untracked > 0 || status.stashes > 0 || status.ahead > 0 {
        theme.warning
    } else {
        theme.success
    };

    let mut label = Vec::with_capacity(9);
    if !compact {
        label.push(Run::bold(
            theme.foreground,
            escape_hash(&trim_branch_name(branch)),
        ));
    }

    let counts: [(&str, usize, Color); 8] = [
        ("\u{F459} ", status.changed, theme.warning),
        ("\u{F196} ", insertions, theme.success),
        ("\u{F147} ", deletions, theme.danger),
        ("\u{F474} ", status.untracked, theme.muted),
        ("\u{EB4B} ", status.stashes, theme.info_bright),
        ("\u{F0158} ", status.conflicts, theme.danger_bright),
        ("↑", status.ahead, theme.info_bright),
        ("↓", status.behind, theme.danger),
    ];
    for (prefix, count, color) in counts {
        if count > 0 {
            // Compact drops the branch, so the first count has no lead space.
            let lead = if label.is_empty() { "" } else { " " };
            label.push(Run::bold(color, format!("{lead}{prefix}{count}")));
        }
    }

    Module {
        chip: Chip::Color(chip),
        icon: BRANCH_ICON,
        label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;
    use crate::tmux_renderer::{render_module, Style, ThemeHex};

    fn render(module: &Module, transparent: bool) -> String {
        let mut out = String::new();
        render_module(&mut out, &ThemeHex::new(themes::HARD, transparent), Style::Capsule, module);
        out
    }

    #[test]
    fn renders_dirty_repo_exactly() {
        let status = ParsedStatusV2 {
            branch: Some("feat/#12-añadir-soporte-unicode-largo".to_owned()),
            ahead: 2,
            behind: 0,
            changed: 3,
            untracked: 4,
            conflicts: 0,
            stashes: 1,
        };
        let module = build(themes::HARD, status.branch.as_deref().unwrap(), &status, 41, 12, false);
        assert_eq!(
            "#[fg=#d79921,bg=#1b1b1b,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#d79921,bold]\u{F418} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,bold]feat/##12-añadir-soporte-u...\
             #[fg=#d79921,bold] \u{F459} 3#[fg=#98971a,bold] \u{F196} 41#[fg=#fb4934,bold] \u{F147} 12\
             #[fg=#a89984,bold] \u{F474} 4#[fg=#8ec07c,bold] \u{EB4B} 1#[fg=#8ec07c,bold] ↑2\
             #[fg=#282828,bg=#1b1b1b,nobold]\u{E0B4}",
            render(&module, false)
        );
    }

    #[test]
    fn compact_drops_branch_and_first_lead_space() {
        let status = ParsedStatusV2 {
            branch: Some("main".to_owned()),
            behind: 4,
            conflicts: 2,
            ..ParsedStatusV2::default()
        };
        let module = build(themes::HARD, "main", &status, 0, 0, true);
        assert_eq!(
            "#[fg=#fb4934,bg=default,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#fb4934,bold]\u{F418} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fb4934,bold]\u{F0158} 2#[fg=#fb4934,bold] ↓4\
             #[fg=#282828,bg=default,nobold]\u{E0B4}",
            render(&module, true)
        );
    }

    #[test]
    fn clean_repo_is_success_with_branch_only() {
        let status = ParsedStatusV2 {
            branch: Some("main".to_owned()),
            ..ParsedStatusV2::default()
        };
        let module = build(themes::HARD, "main", &status, 0, 0, false);
        assert_eq!(Chip::Color(themes::HARD.success), module.chip);
        assert_eq!(vec![Run::bold(themes::HARD.foreground, "main")], module.label);
        assert!(build(themes::HARD, "main", &status, 0, 0, true).label.is_empty());
    }
}
