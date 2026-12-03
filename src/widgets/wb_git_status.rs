use std::env;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::SystemTime;

use crate::core::cache::{canonical_key, read_cache_any_age, scoped_cache_path, write_cache};
use crate::core::util::run_git_command;
use crate::core::Theme;
use crate::tmux_renderer::{Chip, Module, Run};

/// Raw forge data — theme-independent, so the background refresh subcommand
/// can recompute it without knowing the theme, and any theme can render it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ForgeData {
    pub provider: ForgeProvider,
    pub pr_count: usize,
    pub review_count: usize,
    pub issue_count: usize,
    pub bug_count: usize,
    pub ci: CiState,
}

/// Latest CI run/pipeline of the current branch.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CiState {
    /// No CI known (Codeberg, no runs, detached HEAD, CLI error).
    #[default]
    None,
    Ok,
    Running,
    Failed,
}

impl CiState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Ok => "ok",
            Self::Running => "run",
            Self::Failed => "fail",
        }
    }

    fn from_cache(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "ok" => Some(Self::Ok),
            "run" => Some(Self::Running),
            "fail" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ForgeProvider {
    #[default]
    None,
    Github,
    Gitlab,
    Codeberg,
}

impl ForgeProvider {
    fn icon(self) -> &'static str {
        match self {
            Self::Github => "\u{F408}",
            Self::Gitlab => "\u{E65C}",
            Self::Codeberg => "\u{F328}",
            Self::None => "",
        }
    }
}

/// Serialize raw forge data to the cache file. Line format:
/// `provider pr review issue bug ci` — no theme dependency.
fn serialize(data: &ForgeData) -> String {
    let provider = match data.provider {
        ForgeProvider::Github => "github",
        ForgeProvider::Gitlab => "gitlab",
        ForgeProvider::Codeberg => "codeberg",
        ForgeProvider::None => "none",
    };
    format!(
        "{provider} {} {} {} {} {}",
        data.pr_count,
        data.review_count,
        data.issue_count,
        data.bug_count,
        data.ci.as_str()
    )
}

/// `none` records a repo without a supported forge so non-forge repos are
/// cached too and don't re-query `git remote` on every render. Anything but
/// exactly six fields (e.g. a pre-CI five-field line) is invalid.
fn deserialize(content: &str) -> Option<ForgeData> {
    let mut parts = content.split_whitespace();
    let provider = match parts.next()? {
        "github" => ForgeProvider::Github,
        "gitlab" => ForgeProvider::Gitlab,
        "codeberg" => ForgeProvider::Codeberg,
        "none" => ForgeProvider::None,
        _ => return None,
    };
    let data = ForgeData {
        provider,
        pr_count: parts.next()?.parse().ok()?,
        review_count: parts.next()?.parse().ok()?,
        issue_count: parts.next()?.parse().ok()?,
        bug_count: parts.next()?.parse().ok()?,
        ci: CiState::from_cache(parts.next()?)?,
    };
    parts.next().is_none().then_some(data)
}

/// Cache key derived from the canonical repo path only — the cached payload
/// is raw (theme-independent) forge data, so no theme hash is needed.
/// A fresh cache hit is a single file read with zero subprocess spawns.
fn cache_path(repo_path: &str) -> String {
    scoped_cache_path("wb", Some(&canonical_key(repo_path)))
}

/// Spawn a fully-detached background process (new session, no stdio) that
/// recomputes the forge cache for `repo_path` and writes it. The statusline
/// returns immediately; the refresh finishes whenever the network round-trips
/// finish. If the child fails to spawn (rare), the next render retries.
fn spawn_background_refresh(repo_path: &str) {
    use std::os::unix::process::CommandExt;
    let exe = match env::current_exe() {
        Ok(e) => e,
        Err(_) => return,
    };
    let mut cmd = Command::new(exe);
    cmd.arg("wb-git-refresh")
        .arg(repo_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // New process group so the child isn't killed when tmux reaps the status
    // process, and isn't tied to our stdout pipe. Combined with null stdio,
    // this fully detaches the refresh from the statusline lifecycle.
    cmd.process_group(0);
    let _ = cmd.spawn();
}

fn provider_from_url(url: &str) -> Option<String> {
    if let Some(rest) = url.strip_prefix("git@") {
        let colon_idx = rest.find(':')?;
        return Some(rest[..colon_idx].to_owned());
    }
    if let Some(rest) = url.strip_prefix("https://") {
        let slash_idx = rest.find('/')?;
        return Some(rest[..slash_idx].to_owned());
    }
    None
}

/// Get the first remote's URL with a single subprocess spawn.
fn get_remote_url(repo_path: &str) -> Option<String> {
    let stdout = run_git_command(
        &["git", "remote", "get-url", "origin"],
        Some(Path::new(repo_path)),
    )
    .ok()?;
    let remote_url = String::from_utf8(stdout)
        .unwrap_or_default()
        .trim()
        .to_owned();
    if remote_url.is_empty() {
        None
    } else {
        Some(remote_url)
    }
}

fn run_gh_command(argv: &[&str], repo_path: &str) -> Result<String, ()> {
    let output = Command::new(argv[0])
        .args(&argv[1..])
        .current_dir(repo_path)
        .output()
        .map_err(|_| ())?;
    if !output.status.success() {
        return Err(());
    }
    // from_utf8 moves the Vec into the String without re-allocating when valid.
    Ok(String::from_utf8(output.stdout).unwrap_or_default())
}

fn command_exists(name: &str) -> bool {
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join(name);
            if candidate.is_file() {
                return true;
            }
        }
    }
    false
}

fn get_codeberg_token() -> Option<String> {
    for var in &["FLAVORS_TMUX_CODEBERG_TOKEN", "CODEBERG_TOKEN"] {
        if let Some(token) = env::var(var).ok().filter(|t| !t.trim().is_empty()) {
            return Some(token.trim().to_owned());
        }
    }
    None
}

fn is_valid_token(token: &str) -> bool {
    token.bytes().all(|c| (0x20..=0x7E).contains(&c))
}

fn parse_codeberg_owner_repo(remote_url: &str) -> Option<String> {
    let start = if let Some(rest) = remote_url.strip_prefix("git@codeberg.org:") {
        rest
    } else {
        remote_url.strip_prefix("https://codeberg.org/")?
    };

    let end = if remote_url.ends_with(".git") {
        remote_url.len() - 4
    } else {
        remote_url.len()
    };

    let start_idx = remote_url.len() - start.len();
    if start_idx >= end {
        return None;
    }
    Some(remote_url[start_idx..end].to_owned())
}

fn count_json_array_items(json_str: &str) -> usize {
    serde_json::from_str::<serde_json::Value>(json_str)
        .ok()
        .and_then(|v| v.as_array().map(|arr| arr.len()))
        .unwrap_or(0)
}

fn count_lines_matching(text: &str, prefix: &str) -> usize {
    text.lines().filter(|line| line.starts_with(prefix)).count()
}

/// Current branch name, `None` on a detached HEAD or outside a repository.
fn current_branch(repo_path: &str) -> Option<String> {
    let stdout = run_git_command(&["git", "branch", "--show-current"], Some(Path::new(repo_path))).ok()?;
    let branch = String::from_utf8(stdout).ok()?.trim().to_owned();
    (!branch.is_empty()).then_some(branch)
}

/// Percent-encode everything outside RFC 3986 unreserved characters.
fn url_encode(value: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(value.len() * 3);
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// First element of a JSON array, if any.
fn first_json_item(json_str: &str) -> Option<serde_json::Value> {
    match serde_json::from_str::<serde_json::Value>(json_str).ok()? {
        serde_json::Value::Array(mut items) if !items.is_empty() => Some(items.swap_remove(0)),
        _ => None,
    }
}

/// `gh run list --json status,conclusion` → completed+success = ok,
/// completed+anything else = fail, otherwise running.
fn parse_github_ci(json_str: &str) -> CiState {
    let Some(run) = first_json_item(json_str) else {
        return CiState::None;
    };
    match (run["status"].as_str(), run["conclusion"].as_str()) {
        (Some("completed"), Some("success")) => CiState::Ok,
        (Some("completed"), _) => CiState::Failed,
        (Some(_), _) => CiState::Running,
        (None, _) => CiState::None,
    }
}

/// GitLab pipelines API → success = ok, failed/canceled = fail,
/// running/pending/created = running, anything else none.
fn parse_gitlab_ci(json_str: &str) -> CiState {
    match first_json_item(json_str).as_ref().and_then(|p| p["status"].as_str()) {
        Some("success") => CiState::Ok,
        Some("failed" | "canceled") => CiState::Failed,
        Some("running" | "pending" | "created") => CiState::Running,
        _ => CiState::None,
    }
}

/// CI state of the current branch's latest run (GitHub) or pipeline (GitLab).
fn fetch_ci(provider: ForgeProvider, repo_path: &str) -> CiState {
    let Some(branch) = current_branch(repo_path) else {
        return CiState::None;
    };
    match provider {
        ForgeProvider::Github => run_gh_command(
            &["gh", "run", "list", "--branch", &branch, "--limit", "1", "--json", "status,conclusion"],
            repo_path,
        )
        .map_or(CiState::None, |json| parse_github_ci(&json)),
        ForgeProvider::Gitlab => {
            let endpoint = format!(
                "projects/:fullpath/pipelines?ref={}&per_page=1",
                url_encode(&branch)
            );
            run_gh_command(&["glab", "api", &endpoint], repo_path)
                .map_or(CiState::None, |json| parse_gitlab_ci(&json))
        }
        ForgeProvider::Codeberg | ForgeProvider::None => CiState::None,
    }
}

/// Run curl with the token passed as a config file on stdin (`-K -`), so it
/// never appears in argv (/proc/*/cmdline) nor touches the filesystem.
fn fetch_with_token(url: &str, token: &str, repo_path: &str) -> String {
    let child = Command::new("curl")
        .args(["-sS", "--fail", "--max-time", "5", "-K", "-", "-L", url])
        .current_dir(repo_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(_) => return String::new(),
    };
    if let Some(mut stdin) = child.stdin.take() {
        // stdin is dropped (closed) at the end of this block so curl sees EOF.
        let _ = writeln!(stdin, "header = \"Authorization: token {token}\"");
    }
    match child.wait_with_output() {
        // from_utf8 moves the Vec into the String without re-allocating when valid.
        Ok(o) if o.status.success() => String::from_utf8(o.stdout).unwrap_or_default(),
        _ => String::new(),
    }
}

/// Fetch raw forge data (PR/review/issue/bug counts + provider) for `repo_path`.
/// Theme-independent — used both by the render path and the background
/// `wb-git-refresh` subcommand.
fn compute_data(repo_path: &str) -> ForgeData {
    let remote_url = match get_remote_url(repo_path) {
        Some(u) => u,
        None => return ForgeData::default(),
    };
    let provider = match provider_from_url(&remote_url) {
        Some(p) => p,
        None => return ForgeData::default(),
    };
    let mut data = ForgeData {
        provider: match provider.as_str() {
            "github.com" => ForgeProvider::Github,
            "gitlab.com" => ForgeProvider::Gitlab,
            "codeberg.org" => ForgeProvider::Codeberg,
            _ => return ForgeData::default(),
        },
        ..ForgeData::default()
    };

    if data.provider == ForgeProvider::Github {
        if !command_exists("gh") {
            return ForgeData::default();
        }

        let pr_args = &[
            "gh", "pr", "list", "--json", "number", "--limit", "100", "--jq", "length",
        ][..];
        let review_args = &[
            "gh",
            "pr",
            "list",
            "--reviewer",
            "@me",
            "--json",
            "number",
            "--limit",
            "100",
            "--jq",
            "length",
        ][..];
        let issues_args = &[
            "gh",
            "issue",
            "list",
            "--json",
            "assignees,labels",
            "--assignee",
            "@me",
            "--limit",
            "100",
            "--jq",
            "length",
        ][..];
        let bugs_args = &[
            "gh",
            "issue",
            "list",
            "--json",
            "labels,assignees",
            "--assignee",
            "@me",
            "--limit",
            "100",
            "--jq",
            "[.[] | select(any(.labels[]?; .name == \"bug\"))] | length",
        ][..];

        let (pr_result, review_result, issues_result, bugs_result, ci) = thread::scope(|s| {
            let pr_t = s.spawn(|| run_gh_command(pr_args, repo_path));
            let review_t = s.spawn(|| run_gh_command(review_args, repo_path));
            let issues_t = s.spawn(|| run_gh_command(issues_args, repo_path));
            let bugs_t = s.spawn(|| run_gh_command(bugs_args, repo_path));
            let ci_t = s.spawn(|| fetch_ci(ForgeProvider::Github, repo_path));
            (
                pr_t.join().unwrap_or(Err(())),
                review_t.join().unwrap_or(Err(())),
                issues_t.join().unwrap_or(Err(())),
                bugs_t.join().unwrap_or(Err(())),
                ci_t.join().unwrap_or_default(),
            )
        });
        data.ci = ci;

        data.pr_count = pr_result
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        data.review_count = review_result
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let total_issues = issues_result
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        data.bug_count = bugs_result
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        data.issue_count = total_issues.saturating_sub(data.bug_count);
    } else if data.provider == ForgeProvider::Gitlab {
        if !command_exists("glab") {
            return ForgeData::default();
        }

        let mr_args: &[&str] = &["glab", "mr", "list"];
        let review_args: &[&str] = &["glab", "mr", "list", "--reviewer=@me"];
        let issue_args: &[&str] = &["glab", "issue", "list"];

        let (mr_result, review_result, issue_result, ci) = thread::scope(|s| {
            let mr_t = s.spawn(|| run_gh_command(mr_args, repo_path));
            let review_t = s.spawn(|| run_gh_command(review_args, repo_path));
            let issue_t = s.spawn(|| run_gh_command(issue_args, repo_path));
            let ci_t = s.spawn(|| fetch_ci(ForgeProvider::Gitlab, repo_path));
            (
                mr_t.join().unwrap_or(Err(())),
                review_t.join().unwrap_or(Err(())),
                issue_t.join().unwrap_or(Err(())),
                ci_t.join().unwrap_or_default(),
            )
        });
        data.ci = ci;

        data.pr_count = mr_result
            .ok()
            .map(|s| count_lines_matching(&s, "!"))
            .unwrap_or(0);
        data.review_count = review_result
            .ok()
            .map(|s| count_lines_matching(&s, "!"))
            .unwrap_or(0);
        data.issue_count = issue_result
            .ok()
            .map(|s| count_lines_matching(&s, "#"))
            .unwrap_or(0);
    } else if data.provider == ForgeProvider::Codeberg {
        if !command_exists("curl") {
            return ForgeData::default();
        }

        let token = match get_codeberg_token() {
            Some(t) if is_valid_token(&t) => t,
            _ => return ForgeData::default(),
        };

        let owner_repo = match parse_codeberg_owner_repo(&remote_url) {
            Some(or) => or,
            None => return ForgeData::default(),
        };

        let api_base = "https://codeberg.org/api/v1";

        let pr_url = format!(
            "{}/repos/{}/pulls?state=open&limit=100",
            api_base, owner_repo
        );
        let issue_url = format!(
            "{}/repos/{}/issues?state=open&limit=100",
            api_base, owner_repo
        );

        let (pr_json, issue_json) = thread::scope(|s| {
            let pr_t = s.spawn(|| fetch_with_token(&pr_url, &token, repo_path));
            let issue_t = s.spawn(|| fetch_with_token(&issue_url, &token, repo_path));
            (
                pr_t.join().unwrap_or_default(),
                issue_t.join().unwrap_or_default(),
            )
        });
        data.pr_count = count_json_array_items(&pr_json);
        data.issue_count = count_json_array_items(&issue_json);
    }

    data
}

/// Forge module for `repo_path`, read from the cache (stale-while-revalidate);
/// nothing in compact layout or for repos without a supported forge.
pub(crate) fn module(theme: Theme, repo_path: &str, cache_ttl: u64, compact: bool) -> Option<Module> {
    if compact {
        return None;
    }
    // Hot path first: a fresh cache hit costs a single file read and zero
    // subprocess spawns (no `git remote` query needed for the key).
    let path = cache_path(repo_path);

    // Stale-while-revalidate: if a cache exists but is older than the TTL,
    // render the stale content immediately and kick off a detached background
    // refresh. The statusline never blocks on gh/glab/curl.
    if let Some((content, age)) = read_cache_any_age(&path) {
        if let Some(data) = deserialize(&content) {
            if age > cache_ttl {
                // Claim the refresh: bump the mtime so concurrent renders see
                // the entry as fresh and don't spawn duplicate refreshers.
                let _ = fs::File::options()
                    .append(true)
                    .open(&path)
                    .and_then(|f| f.set_modified(SystemTime::now()));
                spawn_background_refresh(repo_path);
            }
            return build(theme, &data);
        }
    }

    // Cold miss: never block the status line on network round-trips (~1 s).
    // Record a `none` placeholder so concurrent renders don't spawn duplicate
    // refreshers, render nothing now, and let the detached refresh fill the
    // cache in time for the next status interval.
    write_cache(&path, &serialize(&ForgeData::default()));
    spawn_background_refresh(repo_path);
    None
}

/// Recompute the forge cache for `repo_path` in the background and write it.
/// Called by the detached `wb-git-refresh` subcommand — no rendering, no
/// stdout. Repos without a forge are cached as `none`.
pub fn refresh_cache(repo_path: &str) {
    write_cache(&cache_path(repo_path), &serialize(&compute_data(repo_path)));
}

/// Chip priority: CI failed > CI running > pending reviews > quiet.
fn build(theme: Theme, data: &ForgeData) -> Option<Module> {
    if data.provider == ForgeProvider::None {
        return None;
    }
    let chip = match data.ci {
        CiState::Failed => Chip::Color(theme.danger),
        CiState::Running => Chip::Color(theme.warning),
        _ if data.review_count > 0 => Chip::Color(theme.accent),
        _ => Chip::Quiet,
    };

    let mut label = Vec::with_capacity(5);
    label.push(Run::plain(theme.foreground, format!("\u{F407} {}", data.pr_count)));
    if data.review_count > 0 {
        label.push(Run::bold(theme.accent, format!(" \u{F441} {}", data.review_count)));
    }
    if data.issue_count > 0 {
        label.push(Run::plain(theme.foreground, format!(" \u{F41B} {}", data.issue_count)));
    }
    if data.bug_count > 0 {
        label.push(Run::bold(theme.danger, format!(" \u{F46F} {}", data.bug_count)));
    }
    match data.ci {
        CiState::Running => label.push(Run::bold(theme.warning, " \u{F0996}")),
        CiState::Failed => label.push(Run::bold(theme.danger, " \u{F0159}")),
        CiState::None | CiState::Ok => {}
    }

    Some(Module {
        chip,
        icon: data.provider.icon(),
        label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;
    use crate::tmux_renderer::{render_module, Style, ThemeHex};

    fn render(data: &ForgeData, transparent: bool) -> String {
        let mut out = String::new();
        let module = build(themes::HARD, data).unwrap();
        render_module(&mut out, &ThemeHex::new(themes::HARD, transparent), Style::Capsule, &module);
        out
    }

    #[test]
    fn provider_from_url_extracts_host_from_ssh_and_https_urls() {
        assert_eq!(
            Some("github.com".to_owned()),
            provider_from_url("git@github.com:user/repo.git")
        );
        assert_eq!(
            Some("gitlab.com".to_owned()),
            provider_from_url("https://gitlab.com/user/repo")
        );
        assert_eq!(None, provider_from_url("ftp://example.com/repo"));
    }

    #[test]
    fn parse_codeberg_owner_repo_extracts_owner_repo_from_codeberg_urls() {
        assert_eq!(
            Some("owner/repo".to_owned()),
            parse_codeberg_owner_repo("git@codeberg.org:owner/repo.git")
        );
        assert_eq!(
            Some("owner/repo".to_owned()),
            parse_codeberg_owner_repo("https://codeberg.org/owner/repo")
        );
        assert_eq!(
            None,
            parse_codeberg_owner_repo("https://github.com/owner/repo")
        );
    }

    #[test]
    fn count_lines_matching_counts_lines_with_prefix() {
        let text = "!123\n#456\n!789\n\nabc\n";
        assert_eq!(2, count_lines_matching(text, "!"));
        assert_eq!(1, count_lines_matching(text, "#"));
        assert_eq!(0, count_lines_matching(text, "x"));
    }

    #[test]
    fn ci_failure_takes_chip_priority_and_lists_every_count() {
        let data = ForgeData {
            provider: ForgeProvider::Github,
            pr_count: 2,
            review_count: 1,
            issue_count: 3,
            bug_count: 1,
            ci: CiState::Failed,
        };
        assert_eq!(
            "#[fg=#fb4934,bg=#1b1b1b,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#fb4934,bold]\u{F408} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,nobold]\u{F407} 2\
             #[fg=#d3869b,bold] \u{F441} 1#[fg=#fbf1c7,nobold] \u{F41B} 3#[fg=#fb4934,bold] \u{F46F} 1\
             #[fg=#fb4934,bold] \u{F0159}#[fg=#282828,bg=#1b1b1b,nobold]\u{E0B4}",
            render(&data, false)
        );
    }

    #[test]
    fn ci_running_beats_reviews_and_reviews_beat_quiet() {
        let running = ForgeData {
            provider: ForgeProvider::Gitlab,
            review_count: 1,
            ci: CiState::Running,
            ..ForgeData::default()
        };
        assert_eq!(
            "#[fg=#d79921,bg=default,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#d79921,bold]\u{E65C} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,nobold]\u{F407} 0\
             #[fg=#d3869b,bold] \u{F441} 1#[fg=#d79921,bold] \u{F0996}\
             #[fg=#282828,bg=default,nobold]\u{E0B4}",
            render(&running, true)
        );

        let reviews = ForgeData { ci: CiState::Ok, ..running };
        assert_eq!(Some(Chip::Color(themes::HARD.accent)), build(themes::HARD, &reviews).map(|m| m.chip));
        let quiet = ForgeData { review_count: 0, ..reviews };
        assert_eq!(
            "#[fg=#282828,bg=#1b1b1b,nobold]\u{E0B6}#[fg=#a89984,bg=#282828,bold]\u{E65C} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,nobold]\u{F407} 0\
             #[fg=#282828,bg=#1b1b1b,nobold]\u{E0B4}",
            render(&quiet, false)
        );
    }

    #[test]
    fn cache_line_round_trips_and_rejects_old_five_field_lines() {
        let data = ForgeData {
            provider: ForgeProvider::Github,
            pr_count: 2,
            review_count: 1,
            issue_count: 0,
            bug_count: 4,
            ci: CiState::Running,
        };
        assert_eq!("github 2 1 0 4 run", serialize(&data));
        assert_eq!(Some(data), deserialize("github 2 1 0 4 run\n"));
        assert_eq!(None, deserialize("github 2 1 0 4"));
        assert_eq!(None, deserialize("github 2 1 0 4 run extra"));
        assert_eq!(None, deserialize("github 2 1 0 4 maybe"));
    }

    #[test]
    fn no_provider_or_compact_renders_nothing() {
        let data = ForgeData::default();
        assert_eq!(Some(data), deserialize(&serialize(&data)));
        assert_eq!(None, build(themes::HARD, &data));
        assert_eq!(None, module(themes::HARD, ".", 300, true));
    }

    #[test]
    fn ci_json_maps_to_states() {
        assert_eq!(CiState::Ok, parse_github_ci(r#"[{"status":"completed","conclusion":"success"}]"#));
        assert_eq!(CiState::Failed, parse_github_ci(r#"[{"status":"completed","conclusion":"cancelled"}]"#));
        assert_eq!(CiState::Running, parse_github_ci(r#"[{"status":"in_progress","conclusion":""}]"#));
        assert_eq!(CiState::None, parse_github_ci("[]"));
        assert_eq!(CiState::Ok, parse_gitlab_ci(r#"[{"id":1,"status":"success"}]"#));
        assert_eq!(CiState::Failed, parse_gitlab_ci(r#"[{"status":"canceled"}]"#));
        assert_eq!(CiState::Running, parse_gitlab_ci(r#"[{"status":"pending"}]"#));
        assert_eq!(CiState::None, parse_gitlab_ci(r#"[{"status":"skipped"}]"#));
        assert_eq!(CiState::None, parse_gitlab_ci("not json"));
        assert_eq!("feat%2Flogin%20x", url_encode("feat/login x"));
    }

    #[test]
    fn is_valid_token_rejects_control_characters() {
        assert!(is_valid_token("abc123"));
        assert!(is_valid_token("token_with-special.chars"));
        assert!(!is_valid_token("bad\ntoken"));
        assert!(!is_valid_token("bad\rtoken"));
        assert!(!is_valid_token("\x00null"));
        assert!(!is_valid_token("del\x7F"));
    }
}
