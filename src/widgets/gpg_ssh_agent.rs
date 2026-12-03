use std::env;
use std::process::Command;

use crate::core::Theme;
use crate::tmux_renderer::{Chip, Module, Run};

const SSH_ICON: &str = "\u{F292}";
const GPG_ICON: &str = "\u{F023}";

/// Check whether the SSH agent is running and count loaded keys.
/// Returns `None` when the agent socket is absent or the command fails,
/// `Some(0)` when the agent is running with no identities, and `Some(n)` for the key count.
fn check_ssh_agent() -> Option<usize> {
    env::var_os("SSH_AUTH_SOCK")?;

    let output = Command::new("ssh-add").arg("-l").output().ok()?;
    // Exit 1 = agent reachable but holds no identities; 2 = no agent.
    match output.status.code() {
        Some(0) => {}
        Some(1) => return Some(0),
        _ => return None,
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Some(stdout.lines().filter(|line| !line.trim().is_empty()).count())
}

/// Check whether the GPG agent is running by attempting a connection.
fn check_gpg_agent() -> bool {
    Command::new("gpg-connect-agent")
        .args(["--quiet", "/bye"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Agent module: SSH key count (chip success with keys, warning without)
/// plus a GPG lock when its agent runs; GPG alone shows just the lock.
pub(crate) fn module(theme: Theme) -> Option<Module> {
    build(theme, check_ssh_agent(), check_gpg_agent())
}

fn build(theme: Theme, ssh_count: Option<usize>, gpg_running: bool) -> Option<Module> {
    match ssh_count {
        Some(count) => {
            let mut label = vec![Run::plain(theme.foreground, count.to_string())];
            if gpg_running {
                label.push(Run::plain(theme.foreground, concat!(" ", "\u{F023}")));
            }
            Some(Module {
                chip: Chip::Color(if count > 0 { theme.success } else { theme.warning }),
                icon: SSH_ICON,
                label,
            })
        }
        None if gpg_running => Some(Module {
            chip: Chip::Color(theme.success),
            icon: GPG_ICON,
            label: Vec::new(),
        }),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;

    #[test]
    fn ssh_without_keys_warns_and_appends_gpg_lock() {
        let t = themes::HARD;
        let module = build(t, Some(0), true).unwrap();
        assert_eq!(Chip::Color(t.warning), module.chip);
        assert_eq!(SSH_ICON, module.icon);
        assert_eq!(
            vec![Run::plain(t.foreground, "0"), Run::plain(t.foreground, " \u{F023}")],
            module.label
        );
    }

    #[test]
    fn gpg_alone_is_an_icon_only_success_chip_and_nothing_is_none() {
        let t = themes::HARD;
        let module = build(t, None, true).unwrap();
        assert_eq!((Chip::Color(t.success), GPG_ICON), (module.chip, module.icon));
        assert!(module.label.is_empty());
        assert_eq!(None, build(t, None, false));
    }
}
