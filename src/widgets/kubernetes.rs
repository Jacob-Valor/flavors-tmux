use std::process::Command;

use crate::core::cache::{cached_or_compute, scoped_cache_path};
use crate::core::{Color, Theme};
use crate::tmux_renderer::{Chip, Module, Run};

// kubectl reads/validates the full kubeconfig on every invocation (and can
// hit the cluster API for some subcommands), so it is consistently the
// slowest of the subprocess-backed widgets. Two kubectl calls are needed per
// render (context, then namespace) — caching both together turns that into
// one cheap file read on most renders. Tradeoff: a `kubectl config
// use-context` / namespace switch can take up to this long to show up.
const KUBERNETES_CACHE_TTL_SECS: u64 = 5;

fn get_kubectl_output(argv: &[&str]) -> Option<String> {
    let output = Command::new("kubectl").args(argv).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let trimmed = String::from_utf8(output.stdout).unwrap_or_default().trim().to_owned();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn context_color(theme: Theme, context: &str) -> Color {
    let context = context.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| context.contains(n));
    // "prod"/"stage"/"dev" also match production/staging/development.
    if has(&["prod"]) {
        theme.danger
    } else if has(&["stage", "staging", "dev"]) {
        theme.warning
    } else {
        theme.info
    }
}

fn context_and_namespace() -> String {
    let context = get_kubectl_output(&["config", "current-context"]).unwrap_or_default();
    if context.is_empty() {
        // Cache the miss too, so a machine with no kubeconfig doesn't retry
        // kubectl on every render.
        return String::new();
    }

    let namespace = get_kubectl_output(&[
        "config",
        "view",
        "--minify",
        "--output",
        "jsonpath={..namespace}",
    ])
    .unwrap_or_else(|| String::from("default"));

    format!("{context}\n{namespace}")
}

/// `context/namespace` module, chip coloured by environment (danger=prod,
/// warning=stage/dev, info=other); nothing without a current context.
pub(crate) fn module(theme: Theme) -> Option<Module> {
    let cache_path = scoped_cache_path("kubernetes-context", None);
    let cached = cached_or_compute(&cache_path, KUBERNETES_CACHE_TTL_SECS, context_and_namespace);

    let mut parts = cached.splitn(2, '\n');
    let context = parts.next().filter(|c| !c.is_empty())?;
    let namespace = parts.next().unwrap_or("default");

    Some(Module {
        chip: Chip::Color(context_color(theme, context)),
        icon: "\u{F10FE}",
        label: vec![Run::plain(theme.foreground, format!("{context}/{namespace}"))],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;

    #[test]
    fn context_color_maps_environment_names_semantically() {
        let theme = themes::hard::THEME;
        assert_eq!(theme.danger, context_color(theme, "prod-cluster"));
        assert_eq!(theme.warning, context_color(theme, "staging-cluster"));
        assert_eq!(theme.warning, context_color(theme, "dev-cluster"));
        assert_eq!(theme.info, context_color(theme, "sandbox"));
    }
}
