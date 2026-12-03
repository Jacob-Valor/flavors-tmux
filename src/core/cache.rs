//! Per-user widget cache.
//!
//! Every cache file lives in one private directory —
//! `$XDG_CACHE_HOME/flavors-tmux`, else `$HOME/.cache/flavors-tmux` — created
//! with mode 0700, so names need not be unguessable and other users cannot
//! plant symlinks. An entry is fresh while its age in whole seconds is
//! `<= ttl`.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::LazyLock;
use std::time::SystemTime;

const MAX_CACHE_BYTES: u64 = 8192;

fn hash_key(value: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn resolve_cache_base() -> String {
    let root = env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| Path::new(&home).join(".cache"))
        })
        .unwrap_or_else(env::temp_dir);
    let dir = root.join("flavors-tmux");
    create_private_dir(&dir);
    dir.to_string_lossy().into_owned()
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let _ = fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) {
    let _ = fs::create_dir_all(dir);
}

pub(crate) fn cache_base() -> &'static str {
    static BASE: LazyLock<String> = LazyLock::new(resolve_cache_base);
    &BASE
}

/// Canonical form of a filesystem path used as a cache key, so `.` from two
/// different directories never shares an entry.
pub(crate) fn canonical_key(path: &str) -> Cow<'_, str> {
    match fs::canonicalize(path) {
        Ok(p) => Cow::Owned(p.to_string_lossy().into_owned()),
        Err(_) => Cow::Borrowed(path),
    }
}

/// Cache file path for `name`, optionally keyed by a second value (e.g. a
/// canonical repo path) for widgets whose output varies by directory.
pub(crate) fn scoped_cache_path(name: &str, extra_key: Option<&str>) -> String {
    match extra_key {
        Some(extra) => format!("{}/{name}-{:x}", cache_base(), hash_key(extra)),
        None => format!("{}/{name}", cache_base()),
    }
}

/// Read a fresh cache entry, or compute + write it via `compute` on a miss.
pub(crate) fn cached_or_compute(
    cache_path: &str,
    ttl_seconds: u64,
    compute: impl FnOnce() -> String,
) -> String {
    if let Some(cached) = read_fresh_cache(cache_path, ttl_seconds) {
        return cached;
    }
    let output = compute();
    write_cache(cache_path, &output);
    output
}

/// Read a fresh cache entry: content only when written within `ttl_seconds`.
pub(crate) fn read_fresh_cache(path: &str, ttl_seconds: u64) -> Option<String> {
    if ttl_seconds == 0 {
        return None;
    }
    let (content, age) = read_cache_any_age(path)?;
    (age <= ttl_seconds).then_some(content)
}

/// Atomically replace a cache entry: write a unique, exclusively created temp
/// file next to it, then rename over the target.
pub(crate) fn write_cache(path: &str, output: &str) {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let tmp = format!(
        "{path}.{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| f.write_all(output.as_bytes()));
    if written.is_err() || fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

/// Read a cache entry regardless of age: `(content, age_secs)`. One `open`
/// so mtime and content come from the same inode.
pub(crate) fn read_cache_any_age(path: &str) -> Option<(String, u64)> {
    let file = fs::File::open(path).ok()?;
    let modified = file.metadata().ok()?.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).ok()?.as_secs();

    let mut content = Vec::with_capacity(256);
    file.take(MAX_CACHE_BYTES + 1).read_to_end(&mut content).ok()?;
    if content.len() as u64 > MAX_CACHE_BYTES {
        return None;
    }
    String::from_utf8(content).ok().map(|s| (s, age))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_read_round_trips_and_leaves_no_tmp() {
        let path = scoped_cache_path("test-roundtrip", Some(&format!("{:?}", SystemTime::now())));
        write_cache(&path, "hello");
        assert_eq!(Some("hello".to_owned()), read_fresh_cache(&path, 5));
        assert_eq!(None, read_fresh_cache(&path, 0));
        let dir = Path::new(&path).parent().unwrap();
        let name = Path::new(&path).file_name().unwrap().to_string_lossy().into_owned();
        let leftovers = fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.starts_with(&name) && n.ends_with(".tmp")
            })
            .count();
        assert_eq!(0, leftovers);
        fs::remove_file(&path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn cache_dir_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(cache_base()).unwrap().permissions().mode();
        assert_eq!(0, mode & 0o077);
    }
}
