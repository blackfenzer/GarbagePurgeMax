//! The app theme, Clinical, and its file-type colours. Clinical's own components in `ui`
//! carry the design; this theme keeps library parts (inputs, tooltips, menus) in step.

use gpui_kit::component::{Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Hsla, rgb};

const THEMES: &str = include_str!("../../themes/storage-clinic.json");
const NAME: &str = "Clinical";

/// Loads Clinical and applies it to every window.
pub(super) fn apply(cx: &mut App) {
    if ThemeRegistry::global(cx).themes().get(NAME).is_none()
        && let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(THEMES)
    {
        log::error!("Could not load the app theme: {error}");
        return;
    }
    let Some(config) = ThemeRegistry::global(cx).themes().get(NAME).cloned() else {
        log::error!("The {NAME} theme is missing");
        return;
    };
    Theme::global_mut(cx).apply_config(&config);
    Theme::change(ThemeMode::Light, None, cx);
}

/// Treemap and legend colour for a `scan_engine::FILE_TYPES` name: soft pastels on white.
pub(super) fn type_color(file_type: &str) -> Hsla {
    rgb(match file_type {
        "Video" => 0xfdba8c,
        "Images" => 0x86e5be,
        "Audio" => 0xfbe28a,
        "Documents" => 0xc9b8fb,
        "Archives & disk images" => 0x9cc8fb,
        "Apps & installers" => 0xf7a8d0,
        "Code & data" => 0xaab6ff,
        _ => 0xe4e4e7,
    })
    .into()
}

/// Text drawn on a `type_color` block.
pub(super) fn on_type_color() -> Hsla {
    rgb(0x0a0a0b).into()
}
