#[cfg(target_os = "linux")]
use std::fs;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::time::SystemTime;

#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::core::cache::{read_cache_any_age, scoped_cache_path, write_cache};
use crate::core::{Color, Theme};
use crate::tmux_renderer::{Chip, Module, Run};

const CPU_ICON: &str = "\u{F035B}";
/// Memory icon between the two percentages.
const MEM_SEP: &str = " \u{F061A} ";

struct CpuMemStats {
    cpu_percent: u8,
    mem_percent: u8,
}

#[cfg(target_os = "linux")]
fn parse_line_value(content: &str, prefix: &str) -> usize {
    for line in content.lines() {
        if line.starts_with(prefix) {
            for token in line.split([' ', '\t']) {
                let trimmed = token.trim();
                if !trimmed.is_empty() {
                    if let Ok(val) = trimmed.parse::<usize>() {
                        return val;
                    }
                }
            }
        }
    }
    0
}

#[cfg(target_os = "linux")]
struct CpuStat {
    total: u64,
    idle: u64,
}

#[cfg(target_os = "linux")]
fn parse_cpu_stat_line(line: &str) -> CpuStat {
    let mut total = 0u64;
    let mut idle = 0u64;
    let mut field_idx = 0usize;

    for token in line.split([' ', '\t']) {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(val) = trimmed.parse::<u64>() {
            total += val;
            if field_idx == 3 {
                idle = val;
            }
            if field_idx == 4 {
                idle += val;
            }
            field_idx += 1;
        }
    }

    CpuStat { total, idle }
}

/// Busy percentage between two cumulative `(total, idle)` tick samples.
/// Without a usable previous sample (first render, cache cleared, counters
/// reset by a reboot) the counters themselves are used: they are cumulative
/// since boot, so this is the average load over the uptime, a plausible seed.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn busy_percent(prev: Option<(u64, u64)>, total: u64, idle: u64) -> u8 {
    let (total_delta, idle_delta) = match prev {
        Some((prev_total, prev_idle)) if total > prev_total => {
            (total - prev_total, idle.saturating_sub(prev_idle))
        }
        _ => (total, idle),
    };
    if total_delta == 0 {
        return 0;
    }
    (total_delta.saturating_sub(idle_delta) * 100 / total_delta).min(100) as u8
}

/// CPU busy % since the previous render, from cumulative tick counters.
/// The previous sample lives in the cache, so the window is one status
/// interval and sampling never sleeps.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn cpu_percent_since_last_render(total: u64, idle: u64) -> u8 {
    let cache_path = scoped_cache_path("cpu-sample", None);
    let prev = read_cache_any_age(&cache_path).and_then(|(content, _)| {
        let mut it = content.split_whitespace().skip(1); // leading timestamp
        Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
    });
    let percent = busy_percent(prev, total, idle);

    let now_ns = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    write_cache(&cache_path, &format!("{now_ns} {total} {idle}\n"));
    percent
}

#[cfg(target_os = "linux")]
fn read_linux_stats() -> CpuMemStats {
    let cpu_percent = fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|content| {
            Some(parse_cpu_stat_line(content.lines().next()?.strip_prefix("cpu ")?))
        })
        .map_or(0, |cur| cpu_percent_since_last_render(cur.total, cur.idle));

    let mem_content = match fs::read_to_string("/proc/meminfo") {
        Ok(s) => s,
        Err(_) => {
            return CpuMemStats {
                cpu_percent,
                mem_percent: 0,
            }
        }
    };

    let mem_total = parse_line_value(&mem_content, "MemTotal:");
    let mem_available = {
        let val = parse_line_value(&mem_content, "MemAvailable:");
        if val > 0 {
            val
        } else {
            parse_line_value(&mem_content, "MemFree:")
        }
    };

    #[allow(clippy::manual_checked_ops)]
    let mem_percent: u8 = if mem_total > 0 {
        ((mem_total.saturating_sub(mem_available)) * 100 / mem_total).min(100) as u8
    } else {
        0
    };

    CpuMemStats {
        cpu_percent,
        mem_percent,
    }
}

/// Mach host statistics, read in-process: spawning `top` cost ~140 ms per
/// render, these calls cost microseconds.
#[cfg(target_os = "macos")]
mod mach {
    use std::os::raw::{c_int, c_uint};

    const KERN_SUCCESS: c_int = 0;
    const HOST_CPU_LOAD_INFO: c_int = 3;
    const HOST_VM_INFO64: c_int = 4;
    /// `<mach/machine.h>` CPU_STATE_* indices into `cpu_ticks`.
    const CPU_STATE_IDLE: usize = 2;
    /// `vm_statistics64` is 152 bytes, i.e. 38 `natural_t` words (HOST_VM_INFO64_COUNT).
    const VM_INFO64_WORDS: usize = 38;
    /// Word offsets of the `natural_t` fields read from `vm_statistics64`.
    const FREE: usize = 0;
    const ACTIVE: usize = 1;
    const INACTIVE: usize = 2;
    const WIRED: usize = 3;
    const SPECULATIVE: usize = 23;

    #[repr(C, align(8))]
    struct VmInfo64([u32; VM_INFO64_WORDS]);

    extern "C" {
        fn mach_host_self() -> c_uint;
        fn host_statistics(host: c_uint, flavor: c_int, info: *mut c_int, count: *mut c_uint) -> c_int;
        fn host_statistics64(host: c_uint, flavor: c_int, info: *mut c_int, count: *mut c_uint) -> c_int;
    }

    /// Cumulative `(total, idle)` CPU ticks across all cores since boot. The
    /// kernel counters are 32-bit; when one wraps (weeks of uptime) the next
    /// render sees `total` go backwards and falls back to the since-boot ratio once.
    pub(super) fn cpu_ticks() -> Option<(u64, u64)> {
        let mut ticks = [0u32; 4];
        let mut count = ticks.len() as c_uint;
        // SAFETY: `ticks` is a writable host_cpu_load_info (4 natural_t) and
        // `count` holds its size in words, as host_statistics requires.
        let kr = unsafe {
            host_statistics(mach_host_self(), HOST_CPU_LOAD_INFO, ticks.as_mut_ptr().cast(), &mut count)
        };
        (kr == KERN_SUCCESS).then(|| {
            let total = ticks.iter().map(|&t| u64::from(t)).sum();
            (total, u64::from(ticks[CPU_STATE_IDLE]))
        })
    }

    /// Used % with the same page buckets `vm_stat` reports: used = active +
    /// inactive + wired, total = used + free (free excludes speculative pages).
    pub(super) fn mem_percent() -> Option<u8> {
        let mut info = VmInfo64([0; VM_INFO64_WORDS]);
        let mut count = VM_INFO64_WORDS as c_uint;
        // SAFETY: `info` is an 8-byte aligned, writable vm_statistics64 and
        // `count` holds its size in words, as host_statistics64 requires.
        let kr = unsafe {
            host_statistics64(mach_host_self(), HOST_VM_INFO64, info.0.as_mut_ptr().cast(), &mut count)
        };
        if kr != KERN_SUCCESS {
            return None;
        }
        let w = |i: usize| u64::from(info.0[i]);
        let used = w(ACTIVE) + w(INACTIVE) + w(WIRED);
        let total = used + w(FREE).saturating_sub(w(SPECULATIVE));
        (total > 0).then(|| (used * 100 / total).min(100) as u8)
    }
}

#[cfg(target_os = "macos")]
fn read_darwin_stats() -> CpuMemStats {
    CpuMemStats {
        cpu_percent: mach::cpu_ticks()
            .map_or(0, |(total, idle)| cpu_percent_since_last_render(total, idle)),
        mem_percent: mach::mem_percent().unwrap_or(0),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn read_stats() -> CpuMemStats {
    CpuMemStats {
        cpu_percent: 0,
        mem_percent: 0,
    }
}

#[cfg(target_os = "linux")]
fn read_stats() -> CpuMemStats {
    read_linux_stats()
}

#[cfg(target_os = "macos")]
fn read_stats() -> CpuMemStats {
    read_darwin_stats()
}

fn get_usage_color(percent: u8, theme: Theme) -> Color {
    if percent >= 80 {
        theme.danger
    } else if percent >= 50 {
        theme.warning
    } else {
        theme.success
    }
}

pub(crate) fn module(theme: Theme, compact: bool) -> Option<Module> {
    let stats = read_stats();
    Some(build(theme, stats.cpu_percent, stats.mem_percent, compact))
}

fn build(theme: Theme, cpu: u8, mem: u8, compact: bool) -> Module {
    let max = cpu.max(mem);
    let label = if compact {
        vec![Run::plain(theme.foreground, format!("{max}%"))]
    } else {
        vec![
            Run::plain(theme.foreground, format!("{cpu}%")),
            Run::bold(theme.muted, MEM_SEP),
            Run::plain(theme.foreground, format!("{mem}%")),
        ]
    };
    Module {
        chip: Chip::Color(get_usage_color(max, theme)),
        icon: CPU_ICON,
        label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;
    use crate::tmux_renderer::{render_module, Style, ThemeHex};

    #[cfg(target_os = "linux")]
    #[test]
    fn parse_cpu_stat_line_calculates_total_and_idle_correctly() {
        let result = parse_cpu_stat_line("  100 50 25 200 10 5 3 2");
        assert_eq!(395, result.total);
        assert_eq!(210, result.idle);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parse_line_value_finds_value_in_content() {
        let content = "MemTotal:    16384000 kB\nMemAvailable: 8192000 kB\n";
        assert_eq!(16384000, parse_line_value(content, "MemTotal:"));
        assert_eq!(8192000, parse_line_value(content, "MemAvailable:"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parse_line_value_returns_zero_for_missing_key() {
        let content = "MemTotal: 1000 kB\n";
        assert_eq!(0, parse_line_value(content, "MissingKey:"));
    }

    #[test]
    fn get_usage_color_returns_correct_thresholds() {
        let theme = themes::hard::THEME;
        assert_eq!(theme.danger, get_usage_color(80, theme));
        assert_eq!(theme.danger, get_usage_color(100, theme));
        assert_eq!(theme.warning, get_usage_color(50, theme));
        assert_eq!(theme.warning, get_usage_color(79, theme));
        assert_eq!(theme.success, get_usage_color(49, theme));
        assert_eq!(theme.success, get_usage_color(0, theme));
    }

    #[test]
    fn renders_cpu_and_memory_exactly() {
        let hex = ThemeHex::new(themes::HARD, false);
        let mut out = String::new();
        render_module(&mut out, &hex, Style::Capsule, &build(themes::HARD, 42, 63, false));
        assert_eq!(
            "#[fg=#d79921,bg=#1b1b1b,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#d79921,bold]\u{F035B} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,nobold]42%\
             #[fg=#a89984,bold] \u{F061A} #[fg=#fbf1c7,nobold]63%\
             #[fg=#282828,bg=#1b1b1b,nobold]\u{E0B4}",
            out
        );
    }

    #[test]
    fn compact_shows_the_higher_usage_only() {
        let hex = ThemeHex::new(themes::HARD, false);
        let mut out = String::new();
        render_module(&mut out, &hex, Style::Calm, &build(themes::HARD, 91, 12, true));
        assert_eq!(
            "#[fg=#fb4934,bg=#1b1b1b,bold]\u{F035B} #[fg=#fbf1c7,nobold]91%",
            out
        );
    }

    #[test]
    fn busy_percent_uses_delta_between_samples() {
        // 1000 ticks elapsed, 750 of them idle => 25% busy.
        assert_eq!(25, busy_percent(Some((1000, 900)), 2000, 1650));
    }

    #[test]
    fn busy_percent_falls_back_to_since_boot_without_previous_sample() {
        assert_eq!(40, busy_percent(None, 1000, 600));
    }

    #[test]
    fn busy_percent_falls_back_when_counters_reset() {
        // Counters went backwards (reboot): use the new since-boot totals.
        assert_eq!(10, busy_percent(Some((5000, 4000)), 100, 90));
    }

    #[test]
    fn busy_percent_is_zero_without_ticks() {
        assert_eq!(0, busy_percent(None, 0, 0));
    }
}
