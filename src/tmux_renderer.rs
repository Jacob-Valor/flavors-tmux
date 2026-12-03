//! Theme colour strings and the one module renderer every widget goes
//! through: a [`Module`] becomes a capsule or a calm segment, byte for byte
//! the same as the Bash fallback (`scripts/render.sh`).

use std::borrow::Cow;
use std::fmt::Write;

use crate::core::{Color, Rgb, Theme};

const CAP_L: &str = "\u{E0B6}";
const CAP_R: &str = "\u{E0B4}";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThemeHex {
    theme: Theme,
    /// Status bar colour: `background`, or `default` when transparent.
    bar: String,
    background: String,
    foreground: String,
    surface: String,
    surface_alt: String,
    primary: String,
    primary_bright: String,
    on_primary: String,
    on_primary_bright: String,
    success: String,
    success_bright: String,
    danger: String,
    danger_bright: String,
    warning: String,
    info: String,
    info_bright: String,
    accent: String,
    accent_bright: String,
    emphasis: String,
    muted: String,
    forge_github: String,
    forge_gitlab: String,
    forge_codeberg: String,
}

impl ThemeHex {
    /// `transparent` only swaps the bar colour for `default`; every other
    /// colour (including the chip glyph's `background`) stays opaque.
    pub fn new(theme: Theme, transparent: bool) -> Self {
        let background = color_hex_string(theme.background);
        Self {
            theme,
            bar: if transparent {
                String::from("default")
            } else {
                background.clone()
            },
            background,
            foreground: color_hex_string(theme.foreground),
            surface: color_hex_string(theme.surface),
            surface_alt: color_hex_string(theme.surface_alt),
            primary: color_hex_string(theme.primary),
            primary_bright: color_hex_string(theme.primary_bright),
            on_primary: color_hex_string(theme.on_primary),
            on_primary_bright: color_hex_string(theme.on_primary_bright),
            success: color_hex_string(theme.success),
            success_bright: color_hex_string(theme.success_bright),
            danger: color_hex_string(theme.danger),
            danger_bright: color_hex_string(theme.danger_bright),
            warning: color_hex_string(theme.warning),
            info: color_hex_string(theme.info),
            info_bright: color_hex_string(theme.info_bright),
            accent: color_hex_string(theme.accent),
            accent_bright: color_hex_string(theme.accent_bright),
            emphasis: color_hex_string(theme.emphasis),
            muted: color_hex_string(theme.muted),
            forge_github: color_hex_string(theme.forge_github),
            forge_gitlab: color_hex_string(theme.forge_gitlab),
            forge_codeberg: color_hex_string(theme.forge_codeberg),
        }
    }

    pub const fn theme(&self) -> Theme {
        self.theme
    }

    pub fn bar(&self) -> &str {
        &self.bar
    }

    pub fn color(&self, color: Color) -> Cow<'_, str> {
        let t = &self.theme;
        let s = if color == t.background {
            &self.background
        } else if color == t.foreground {
            &self.foreground
        } else if color == t.surface {
            &self.surface
        } else if color == t.surface_alt {
            &self.surface_alt
        } else if color == t.primary {
            &self.primary
        } else if color == t.primary_bright {
            &self.primary_bright
        } else if color == t.on_primary {
            &self.on_primary
        } else if color == t.on_primary_bright {
            &self.on_primary_bright
        } else if color == t.success {
            &self.success
        } else if color == t.success_bright {
            &self.success_bright
        } else if color == t.danger {
            &self.danger
        } else if color == t.danger_bright {
            &self.danger_bright
        } else if color == t.warning {
            &self.warning
        } else if color == t.info {
            &self.info
        } else if color == t.info_bright {
            &self.info_bright
        } else if color == t.accent {
            &self.accent
        } else if color == t.accent_bright {
            &self.accent_bright
        } else if color == t.emphasis {
            &self.emphasis
        } else if color == t.muted {
            &self.muted
        } else if color == t.forge_github {
            &self.forge_github
        } else if color == t.forge_gitlab {
            &self.forge_gitlab
        } else if color == t.forge_codeberg {
            &self.forge_codeberg
        } else {
            return match color {
                Color::Default => Cow::Borrowed("default"),
                Color::Rgb(rgb) => Cow::Owned(rgb_hex_string(rgb)),
            };
        };
        Cow::Borrowed(s)
    }
}

pub fn color_hex_string(color: Color) -> String {
    match color {
        Color::Default => String::from("default"),
        Color::Rgb(rgb) => rgb_hex_string(rgb),
    }
}

fn rgb_hex_string(rgb: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.r, rgb.g, rgb.b)
}

/// `@flavors-tmux_style`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Style {
    #[default]
    Capsule,
    Calm,
}

impl Style {
    pub const fn from_str(value: &str) -> Option<Self> {
        match value.as_bytes() {
            b"capsule" => Some(Self::Capsule),
            b"calm" => Some(Self::Calm),
            _ => None,
        }
    }
}

/// Icon chip of a module: a solid colour with the glyph in `background`, or
/// the neutral quiet chip (`surface` with a `muted` glyph).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Chip {
    Color(Color),
    Quiet,
}

/// One coloured stretch of label text: `#[fg={color},bold|nobold]{text}`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Run {
    pub color: Color,
    pub bold: bool,
    pub text: Cow<'static, str>,
}

impl Run {
    pub fn bold(color: Color, text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            color,
            bold: true,
            text: text.into(),
        }
    }

    pub fn plain(color: Color, text: impl Into<Cow<'static, str>>) -> Self {
        Self {
            color,
            bold: false,
            text: text.into(),
        }
    }
}

/// A status-line module: chip + icon + label runs. Widgets build one and
/// [`render_module`] turns it into tmux format for the active [`Style`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Module {
    pub chip: Chip,
    pub icon: &'static str,
    pub label: Vec<Run>,
}

fn push_label(out: &mut String, hex: &ThemeHex, label: &[Run]) {
    for run in label {
        let _ = write!(
            out,
            "#[fg={},{}]{}",
            hex.color(run.color),
            if run.bold { "bold" } else { "nobold" },
            run.text,
        );
    }
}

/// Append `module` in the given style (no trailing gap).
pub fn render_module(out: &mut String, hex: &ThemeHex, style: Style, module: &Module) {
    let theme = hex.theme();
    let bar = hex.bar();
    match style {
        Style::Capsule => {
            let (chip_bg, chip_fg) = match module.chip {
                Chip::Color(color) => (color, theme.background),
                Chip::Quiet => (theme.surface, theme.muted),
            };
            let chip_bg = hex.color(chip_bg);
            let surface = hex.color(theme.surface);
            let _ = write!(
                out,
                "#[fg={chip_bg},bg={bar},nobold]{CAP_L}#[fg={},bg={chip_bg},bold]{} #[fg={},bg={surface},nobold] ",
                hex.color(chip_fg),
                module.icon,
                hex.color(theme.foreground),
            );
            push_label(out, hex, &module.label);
            let _ = write!(out, "#[fg={surface},bg={bar},nobold]{CAP_R}");
        }
        Style::Calm => {
            let icon_color = match module.chip {
                Chip::Color(color) => color,
                Chip::Quiet => theme.muted,
            };
            let _ = write!(
                out,
                "#[fg={},bg={bar},bold]{} ",
                hex.color(icon_color),
                module.icon,
            );
            push_label(out, hex, &module.label);
        }
    }
}

/// Gap after a module: one space for capsules, the muted `·` separator for calm.
pub fn push_gap(out: &mut String, hex: &ThemeHex, style: Style) {
    match style {
        Style::Capsule => out.push(' '),
        Style::Calm => {
            let _ = write!(
                out,
                "#[fg={},bg={},nobold] · ",
                hex.color(hex.theme().muted),
                hex.bar(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes;

    fn sample() -> Module {
        let t = themes::HARD;
        Module {
            chip: Chip::Color(t.success),
            icon: "\u{F418}",
            label: vec![Run::bold(t.foreground, "main"), Run::plain(t.warning, " 3")],
        }
    }

    #[test]
    fn color_hex_string_formats_correctly() {
        assert_eq!("#1b1b1b", color_hex_string(Color::hex(0x1b1b1b)));
        assert_eq!("default", color_hex_string(Color::Default));
    }

    #[test]
    fn theme_hex_reuses_precomputed_theme_color_strings() {
        let theme = themes::HARD;
        let hex = ThemeHex::new(theme, false);

        assert_eq!("#1b1b1b", hex.color(theme.background));
        assert_eq!("#1b1b1b", hex.bar());
        assert_eq!("#fbf1c7", hex.color(theme.foreground));
        assert_eq!("default", hex.color(Color::Default));
        assert_eq!("#123456", hex.color(Color::hex(0x123456)));
    }

    #[test]
    fn capsule_renders_exact_bytes() {
        let hex = ThemeHex::new(themes::HARD, false);
        let mut out = String::new();
        render_module(&mut out, &hex, Style::Capsule, &sample());
        assert_eq!(
            "#[fg=#98971a,bg=#1b1b1b,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#98971a,bold]\u{F418} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,bold]main#[fg=#d79921,nobold] 3\
             #[fg=#282828,bg=#1b1b1b,nobold]\u{E0B4}",
            out
        );
    }

    #[test]
    fn transparent_capsule_uses_default_bar_but_opaque_chip_glyph() {
        let hex = ThemeHex::new(themes::HARD, true);
        let mut out = String::new();
        render_module(&mut out, &hex, Style::Capsule, &sample());
        assert_eq!(
            "#[fg=#98971a,bg=default,nobold]\u{E0B6}#[fg=#1b1b1b,bg=#98971a,bold]\u{F418} \
             #[fg=#fbf1c7,bg=#282828,nobold] #[fg=#fbf1c7,bold]main#[fg=#d79921,nobold] 3\
             #[fg=#282828,bg=default,nobold]\u{E0B4}",
            out
        );
    }

    #[test]
    fn quiet_capsule_uses_surface_chip_and_muted_glyph() {
        let t = themes::HARD;
        let hex = ThemeHex::new(t, false);
        let module = Module {
            chip: Chip::Quiet,
            icon: "\u{F0954}",
            label: vec![Run::bold(t.emphasis, "18:30")],
        };
        let mut out = String::new();
        render_module(&mut out, &hex, Style::Capsule, &module);
        assert_eq!(
            format!(
                "#[fg=#282828,bg=#1b1b1b,nobold]\u{E0B6}#[fg={muted},bg=#282828,bold]\u{F0954} \
                 #[fg=#fbf1c7,bg=#282828,nobold] #[fg={emph},bold]18:30\
                 #[fg=#282828,bg=#1b1b1b,nobold]\u{E0B4}",
                muted = hex.color(t.muted),
                emph = hex.color(t.emphasis),
            ),
            out
        );
    }

    #[test]
    fn calm_renders_icon_on_bar_then_runs_and_muted_gap() {
        let t = themes::HARD;
        let hex = ThemeHex::new(t, false);
        let mut out = String::new();
        render_module(&mut out, &hex, Style::Calm, &sample());
        push_gap(&mut out, &hex, Style::Calm);
        let quiet = Module {
            chip: Chip::Quiet,
            icon: "\u{F0954}",
            label: Vec::new(),
        };
        render_module(&mut out, &hex, Style::Calm, &quiet);
        assert_eq!(
            format!(
                "#[fg=#98971a,bg=#1b1b1b,bold]\u{F418} #[fg=#fbf1c7,bold]main#[fg=#d79921,nobold] 3\
                 #[fg={muted},bg=#1b1b1b,nobold] · #[fg={muted},bg=#1b1b1b,bold]\u{F0954} ",
                muted = hex.color(t.muted),
            ),
            out
        );
    }
}
