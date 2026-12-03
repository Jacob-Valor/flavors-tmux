use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::core::cache::{read_fresh_cache, scoped_cache_path, write_cache};
use crate::core::util::escape_hash;
use crate::core::Theme;
use crate::tmux_renderer::{Chip, Module, Run};

const CACHE_TTL_SECONDS: u64 = 2;

fn absolute_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    if path.is_absolute() {
        return path.to_path_buf();
    }
    match std::env::current_dir() {
        Ok(current) => current.join(path),
        Err(_) => path.to_path_buf(),
    }
}

fn cache_path(absolute_cwd: &Path) -> String {
    scoped_cache_path("cwd", Some(&absolute_cwd.to_string_lossy()))
}

fn git_repo_root(cwd: &Path) -> String {
    match Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(cwd)
        .output()
    {
        Ok(output) if output.status.success() => {
            String::from_utf8(output.stdout).unwrap_or_default().trim().to_owned()
        }
        _ => String::new(),
    }
}

fn cached_git_repo_root(absolute_cwd: &Path) -> String {
    let path = cache_path(absolute_cwd);
    if let Some(cached) = read_fresh_cache(&path, CACHE_TTL_SECONDS) {
        return cached;
    }

    let repo_root = git_repo_root(absolute_cwd);
    write_cache(&path, &repo_root);
    repo_root
}

fn display_path(basename: String, repo_root: &str) -> String {
    if repo_root.is_empty() {
        return basename;
    }

    let repo_name = Path::new(repo_root)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if repo_name.is_empty() || repo_name == basename {
        basename
    } else {
        format!("{}/{}", repo_name, basename)
    }
}

/// Quiet directory module: `basename` outside a git repo, `repo-name/basename`
/// inside one. Nothing in compact layout.
pub(crate) fn module(theme: Theme, cwd: &str, compact: bool) -> Option<Module> {
    if compact || cwd.is_empty() {
        return None;
    }

    let path = Path::new(cwd);
    let basename = path.file_name()?.to_string_lossy().into_owned();
    let absolute_cwd = absolute_path(path);
    let repo_root = cached_git_repo_root(&absolute_cwd);
    let display_path = display_path(basename, &repo_root);

    Some(Module {
        chip: Chip::Quiet,
        icon: "\u{F024B}",
        label: vec![Run::bold(theme.foreground, escape_hash(&display_path))],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;

    #[test]
    fn cwd_module_is_quiet_and_escapes_hash() {
        let dir = std::env::temp_dir().join("flavors#tmux-cwd-test");
        std::fs::create_dir_all(&dir).unwrap();
        let module = module(themes::HARD, &dir.to_string_lossy(), false).unwrap();
        assert_eq!(Chip::Quiet, module.chip);
        assert_eq!(vec![Run::bold(themes::HARD.foreground, "flavors##tmux-cwd-test")], module.label);
        assert_eq!(None, super::module(themes::HARD, "/tmp", true));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn display_path_uses_basename_when_repo_root_is_empty() {
        let output = display_path(String::from("project"), "");

        assert_eq!(output, "project");
    }

    #[test]
    fn display_path_prefixes_repo_name_when_inside_repo_subdir() {
        let output = display_path(String::from("src"), "/work/project");

        assert_eq!(output, "project/src");
    }

    #[test]
    fn run_uses_fresh_cached_repo_root_when_present() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let cwd = std::env::temp_dir().join(format!("flavors-tmux-cwd-test-{unique}"));
        std::fs::create_dir_all(&cwd).unwrap();
        let absolute_cwd = absolute_path(&cwd);
        let cache = cache_path(&absolute_cwd);
        write_cache(&cache, "/work/fake-repo");

        let output = module(themes::HARD, &cwd.to_string_lossy(), false).unwrap();

        assert!(output.label[0].text.starts_with("fake-repo/"));
        std::fs::remove_file(cache).unwrap();
        std::fs::remove_dir_all(cwd).unwrap();
    }
}
