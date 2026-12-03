use std::io::Write;

use flavors_tmux::cli::args::{parse_args, Args, ParseArgsError};
use flavors_tmux::themes;
use flavors_tmux::tmux_renderer;
use flavors_tmux::widgets;
use flavors_tmux::widgets::status::WidgetConfig;

/// Write output to stdout or return a non-zero exit code on failure.
macro_rules! write_output {
    ($dst:expr, $bytes:expr) => {
        if $dst.write_all($bytes.as_bytes()).is_err() {
            return 1;
        }
    };
}

const USAGE: &str = "\
Usage: flavors-tmux <command> [options]

Commands:
  custom-number <id> <style>          Format a number with a glyph style
  datetime --theme <name> [opts]      Render datetime widget
  battery --theme <name> [opts]       Render battery widget
  git-status --theme <name> <path>    Render git status widget
  wb-git-status --theme <name> <path> Render GitHub/GitLab status widget
  wb-git-refresh <path>               Recompute forge cache in background
  cpu-memory --theme <name>           Render CPU and memory usage widget
  kubernetes --theme <name>           Render Kubernetes context widget
  cwd --theme <name> <path>           Render current working directory widget
  gpg-ssh-agent --theme <name>        Render GPG/SSH agent status widget
  disk --theme <name> <path>          Render low disk space widget
  status --theme <name> <widgets>     Render comma-separated widgets in one call
  theme <name> <key>                  Look up a theme color
  theme-list                          List available themes
  help, -h, --help                    Show this help

Options:
  --theme <name>                      Theme name (default: monokai_nebula)
  --style <capsule|calm>              Module style (default: capsule)
  --compact <0|1>                     Compact layout for narrow clients (default: 0)
  --format <12H|24H|hide>             Time format (datetime)
  --name <battery-name>               Battery name (battery)
  --low-threshold <n>                 Low battery threshold (battery, default: 20)
  --threshold <n>                     Show disk below this free % (disk, default: 10)
  --disk-threshold <n>                Same as --threshold (status)
  -c, --cache-ttl <seconds>           Forge widget cache TTL (default: 300)
  --transparent                       Use default terminal background
  --pane-path <path>                  Pane directory for git/cwd/disk widgets (status)

Styles for custom-number:
  arabic, fsquare, hsquare, dsquare, super, sub, earabic, hide
";

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let raw_refs: Vec<&str> = raw_args.iter().map(|s| s.as_str()).collect();

    let code = run(&raw_refs);
    std::process::exit(code);
}

fn widget_config<'a>(args: &Args<'a>, pane_path: &'a str) -> WidgetConfig<'a> {
    WidgetConfig {
        theme: themes::by_name(args.theme),
        transparent: args.transparent,
        pane_path,
        battery_name: args.battery_name,
        low_threshold: args.low_threshold,
        time_format: args.time_format,
        cache_ttl: args.cache_ttl,
        style: args.style,
        compact: args.compact,
        disk_threshold: args.disk_threshold,
    }
}

/// Per-widget subcommand → (status widget name, whether it takes a path).
fn widget_command(command: &str) -> Option<(&'static str, bool)> {
    Some(match command {
        "datetime" => ("datetime", false),
        "battery" => ("battery", false),
        "git-status" => ("git", true),
        "wb-git-status" => ("wb-git", true),
        "cpu-memory" => ("cpu", false),
        "kubernetes" => ("kubernetes", false),
        "cwd" => ("cwd", true),
        "gpg-ssh-agent" => ("gpg-ssh", false),
        "disk" => ("disk", true),
        _ => return None,
    })
}

fn run(raw_args: &[&str]) -> i32 {
    if matches!(raw_args.first(), Some(&("help" | "-h" | "--help"))) {
        print!("{USAGE}");
        return 0;
    }

    let args = match parse_args(raw_args) {
        Ok(args) => args,
        Err(err) => {
            eprint!("{}", USAGE);
            return match err {
                ParseArgsError::Usage => 2,
                ParseArgsError::MissingValue => 6,
                ParseArgsError::InvalidFormat => 9,
                ParseArgsError::InvalidNumber => 8,
                ParseArgsError::UnknownOption => 7,
            };
        }
    };

    let stdout = std::io::stdout();
    let mut out = stdout.lock();

    if let Some((widget, needs_path)) = widget_command(args.command) {
        let pane_path = if needs_path {
            let Some(&path) = args.positional.first() else {
                eprintln!("Usage: flavors-tmux {} --theme <name> <path>", args.command);
                return 2;
            };
            path
        } else {
            "."
        };
        let output = widgets::status::run_widget(widget_config(&args, pane_path), widget);
        write_output!(out, output);
        return 0;
    }

    match args.command {
        "custom-number" => match widgets::custom_number::run(&args.positional) {
            Ok(output) => {
                write_output!(out, output);
                0
            }
            Err(widgets::custom_number::CustomNumberError::Usage) => {
                eprint!("{}", USAGE);
                2
            }
            Err(widgets::custom_number::CustomNumberError::InvalidFormat) => 9,
        },

        // Detached background refresh for the forge widget (stale-while-
        // revalidate). Spawned by the statusline when the cache is stale;
        // recomputes the raw forge data and writes the cache, then exits.
        "wb-git-refresh" => {
            if let Some(path) = args.positional.first() {
                widgets::wb_git_status::refresh_cache(path);
            }
            0
        }

        "status" => {
            let Some(show_str) = args.positional.first() else {
                eprintln!("Usage: flavors-tmux status --theme <name> [--pane-path <path>] <widget,...>");
                return 2;
            };
            let show_names: Vec<&str> = show_str
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .take(16)
                .collect();

            let cfg = widget_config(&args, args.pane_path.unwrap_or("."));
            let output = widgets::status::run(cfg, &show_names);
            write_output!(out, output);
            0
        }

        "theme" => {
            if args.positional.len() < 2 {
                eprintln!("Usage: flavors-tmux theme <name> <key>");
                return 2;
            }
            let Some(theme) = themes::try_by_name(args.positional[0]) else {
                eprintln!("Unknown theme: {}", args.positional[0]);
                return 4;
            };
            match theme.lookup(args.positional[1]) {
                Some(color) => {
                    if writeln!(out, "{}", tmux_renderer::color_hex_string(color)).is_err() {
                        return 1;
                    }
                    0
                }
                None => {
                    eprintln!("Unknown key: {}", args.positional[1]);
                    5
                }
            }
        }

        "theme-list" => {
            for name in themes::NAMES {
                if writeln!(out, "{}", name).is_err() {
                    return 1;
                }
            }
            0
        }

        _ => {
            eprintln!("Unknown command: {}\n{}", args.command, USAGE);
            3
        }
    }
}
