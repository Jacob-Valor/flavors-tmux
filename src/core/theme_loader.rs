use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::core::{Color, Theme};
use crate::themes::hard;

#[derive(Debug)]
pub enum ThemeLoaderError {
    Read,
    Json,
}

impl From<std::io::Error> for ThemeLoaderError {
    fn from(_: std::io::Error) -> Self {
        Self::Read
    }
}

impl From<serde_json::Error> for ThemeLoaderError {
    fn from(_: serde_json::Error) -> Self {
        Self::Json
    }
}

#[derive(Deserialize)]
struct PartialTheme {
    background: Option<String>,
    foreground: Option<String>,
    surface: Option<String>,
    surface_alt: Option<String>,
    primary: Option<String>,
    primary_bright: Option<String>,
    on_primary: Option<String>,
    on_primary_bright: Option<String>,
    success: Option<String>,
    success_bright: Option<String>,
    danger: Option<String>,
    danger_bright: Option<String>,
    warning: Option<String>,
    info: Option<String>,
    info_bright: Option<String>,
    accent: Option<String>,
    accent_bright: Option<String>,
    emphasis: Option<String>,
    muted: Option<String>,
    forge_github: Option<String>,
    forge_gitlab: Option<String>,
    forge_codeberg: Option<String>,
}

fn parse_color_field(value: Option<&str>, default: Color) -> Color {
    let Some(raw) = value else {
        return default;
    };
    if raw == "default" {
        return Color::Default;
    }
    let Some(hex) = raw.strip_prefix('#') else {
        return default;
    };
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return default;
    }
    match u32::from_str_radix(hex, 16) {
        Ok(value) => Color::hex(value),
        Err(_) => default,
    }
}

fn load_from_partial(partial: &PartialTheme) -> Theme {
    let default = hard::THEME;
    // `surface_alt` must always equal `background`, so it defaults to the
    // parsed background rather than hard's.
    let background = parse_color_field(partial.background.as_deref(), default.background);
    Theme {
        background,
        foreground: parse_color_field(partial.foreground.as_deref(), default.foreground),
        surface: parse_color_field(partial.surface.as_deref(), default.surface),
        surface_alt: parse_color_field(partial.surface_alt.as_deref(), background),
        primary: parse_color_field(partial.primary.as_deref(), default.primary),
        primary_bright: parse_color_field(
            partial.primary_bright.as_deref(),
            default.primary_bright,
        ),
        on_primary: parse_color_field(partial.on_primary.as_deref(), default.on_primary),
        on_primary_bright: parse_color_field(
            partial.on_primary_bright.as_deref(),
            default.on_primary_bright,
        ),
        success: parse_color_field(partial.success.as_deref(), default.success),
        success_bright: parse_color_field(
            partial.success_bright.as_deref(),
            default.success_bright,
        ),
        danger: parse_color_field(partial.danger.as_deref(), default.danger),
        danger_bright: parse_color_field(partial.danger_bright.as_deref(), default.danger_bright),
        warning: parse_color_field(partial.warning.as_deref(), default.warning),
        info: parse_color_field(partial.info.as_deref(), default.info),
        info_bright: parse_color_field(partial.info_bright.as_deref(), default.info_bright),
        accent: parse_color_field(partial.accent.as_deref(), default.accent),
        accent_bright: parse_color_field(partial.accent_bright.as_deref(), default.accent_bright),
        emphasis: parse_color_field(partial.emphasis.as_deref(), default.emphasis),
        muted: parse_color_field(partial.muted.as_deref(), default.muted),
        forge_github: parse_color_field(partial.forge_github.as_deref(), default.forge_github),
        forge_gitlab: parse_color_field(partial.forge_gitlab.as_deref(), default.forge_gitlab),
        forge_codeberg: parse_color_field(
            partial.forge_codeberg.as_deref(),
            default.forge_codeberg,
        ),
    }
}

pub fn load_from_json_str(content: &str) -> Result<Theme, ThemeLoaderError> {
    let partial: PartialTheme = serde_json::from_str(content)?;
    Ok(load_from_partial(&partial))
}

pub fn load_from_file(path: &Path) -> Result<Theme, ThemeLoaderError> {
    load_from_json_str(&fs::read_to_string(path)?)
}

pub fn custom_theme_path(name: &str) -> Option<PathBuf> {
    if !is_safe_custom_theme_name(name) {
        return None;
    }
    let home = env::var_os("HOME")?;
    let mut path = PathBuf::from(home);
    path.push(".config");
    path.push("flavors-tmux");
    path.push("themes");
    path.push(format!("{name}.json"));
    Some(path)
}

pub fn is_safe_custom_theme_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_theme_names_reject_path_traversal() {
        assert!(is_safe_custom_theme_name("my_theme-1"));
        assert!(!is_safe_custom_theme_name("../hard"));
        assert!(!is_safe_custom_theme_name("nested/theme"));
        assert!(!is_safe_custom_theme_name(""));
    }

    #[test]
    fn custom_themes_fall_back_to_hard_colors_for_missing_keys() -> Result<(), ThemeLoaderError> {
        let theme = load_from_json_str("{\"background\":\"#123456\"}")?;
        assert_eq!(Color::hex(0x123456), theme.background);
        assert_eq!(hard::THEME.foreground, theme.foreground);
        assert_eq!(theme.background, theme.surface_alt);
        Ok(())
    }

    #[test]
    fn invalid_color_values_fall_back_to_defaults() -> Result<(), ThemeLoaderError> {
        let theme = load_from_json_str(
            r##"{"foreground":"#12345g","surface":"+12345","muted":"123456","accent":"#1234","emphasis":"default"}"##,
        )?;
        assert_eq!(hard::THEME.foreground, theme.foreground);
        assert_eq!(hard::THEME.surface, theme.surface);
        assert_eq!(hard::THEME.muted, theme.muted);
        assert_eq!(hard::THEME.accent, theme.accent);
        assert_eq!(Color::Default, theme.emphasis);
        Ok(())
    }

    #[test]
    fn sign_prefixed_hex_is_rejected() {
        assert_eq!(Color::Default, parse_color_field(Some("#+12345"), Color::Default));
    }

    #[test]
    fn malformed_json_is_an_error() {
        assert!(matches!(
            load_from_json_str("{\"background\": "),
            Err(ThemeLoaderError::Json)
        ));
        assert!(matches!(
            load_from_json_str("{\"background\": 5}"),
            Err(ThemeLoaderError::Json)
        ));
    }
}
