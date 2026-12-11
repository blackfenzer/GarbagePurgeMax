//! Show in Finder/Explorer, Open, and Quick Look for a scanned file or folder. Each hands
//! the path to the operating system, so previews use the apps the user already has. Nothing
//! here changes a file, but Open can run one, so code is only ever revealed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, Div, ElementId, InteractiveElement as _, ParentElement as _, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::ui;

/// Extensions the operating system would run, launch or install when opened.
const RUNS_CODE: [&str; 36] = [
    "action",
    "app",
    "appimage",
    "applescript",
    "bash",
    "bat",
    "cmd",
    "com",
    "command",
    "cpl",
    "deb",
    "desktop",
    "exe",
    "hta",
    "inf",
    "jar",
    "js",
    "jse",
    "lnk",
    "msc",
    "msi",
    "msix",
    "pkg",
    "ps1",
    "py",
    "pyw",
    "reg",
    "rpm",
    "run",
    "scpt",
    "scr",
    "sh",
    "tool",
    "vbs",
    "workflow",
    "wsf",
];

const REVEAL_LABEL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(windows) {
    "Show in Explorer"
} else {
    "Show in folder"
};

/// An action's tint: icon colour and soft background.
#[derive(Clone, Copy)]
pub(super) enum Tint {
    /// Open: green.
    Go,
    /// Reveal: violet.
    Place,
    /// Quick Look: amber.
    Preview,
    /// Details: blue.
    Info,
    /// Move to Trash: red.
    Danger,
}

impl Tint {
    fn colors(self) -> (u32, u32) {
        match self {
            Self::Go => (0x067647, 0xecfdf3),
            Self::Place => (0x6d28d9, 0xf5f3ff),
            Self::Preview => (0xb54708, 0xfff6e5),
            Self::Info => (0x1d4ed8, 0xeff4ff),
            Self::Danger => (0xb42318, 0xfef3f2),
        }
    }
}

/// Open, Show in Finder and Quick Look for `path` as tinted icon buttons, each naming its
/// action in a tooltip; `id` keeps their element ids distinct between views.
pub(super) fn buttons(id: &'static str, path: &Path) -> Div {
    div()
        .flex()
        .justify_center()
        .gap(px(8.))
        .children(icon_buttons(id, path))
}

/// The same buttons, for callers that add their own to the row.
pub(super) fn icon_buttons(id: &'static str, path: &Path) -> Vec<Stateful<Div>> {
    let runs_code = runs_code(path);
    let reveal = path.to_path_buf();
    let open = path.to_path_buf();
    let look = path.to_path_buf();
    let open_button = if runs_code {
        icon_button(
            (id, 1usize),
            IconName::ExternalLink,
            Tint::Go,
            "Opening would run code, so it is only revealed",
        )
        .opacity(0.45)
        .cursor_default()
    } else {
        icon_button((id, 1usize), IconName::ExternalLink, Tint::Go, "Open")
            .on_click(move |_, _, cx| open_unless_executable(&open, cx))
    };
    let mut buttons = vec![
        open_button,
        icon_button(
            (id, 0usize),
            IconName::FolderOpen,
            Tint::Place,
            REVEAL_LABEL,
        )
        .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
    ];
    if cfg!(target_os = "macos") {
        buttons.push(
            icon_button((id, 2usize), IconName::Eye, Tint::Preview, "Quick Look")
                .on_click(move |_, _, _| quick_look(look.clone())),
        );
    }
    buttons
}

/// A 32 px tinted icon button whose tooltip names its action.
pub(super) fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    tint: Tint,
    tooltip: &'static str,
) -> Stateful<Div> {
    let (ink, background) = tint.colors();
    ui::with_tooltip(
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(32.))
            .rounded(px(9.))
            .bg(ui::color(background))
            .text_color(ui::color(ink))
            .cursor_pointer()
            .hover(move |button| button.border_1().border_color(ui::color(ink)))
            .child(Icon::new(icon).small()),
        tooltip,
    )
}

/// Whether opening `path` would run it, judged by its name alone so rendering does no I/O.
fn runs_code(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            RUNS_CODE
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

/// Opens `path` in its default app. A file marked executable would run instead, Finder
/// sends extensionless scripts to Terminal, so it is revealed.
fn open_unless_executable(path: &Path, cx: &mut App) {
    if is_executable(path) {
        log::info!("Revealing {} instead of running it", path.display());
        cx.reveal_path(path);
    } else {
        cx.open_with_system(path);
    }
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    false
}

/// The Finder spacebar preview: images, audio, video, HTML and documents, in a panel that
/// plays nothing until asked. Scan paths are absolute, so `qlmanage` never reads one as a flag.
fn quick_look(path: PathBuf) {
    if !path.is_absolute() {
        return;
    }
    // `qlmanage -p` aborts inside AVKit on movies (seen with .mp4 on macOS 27), so video and
    // audio preview in QuickTime Player instead, which only plays them.
    let media = matches!(scan_engine::file_type(&path), "Video" | "Audio");
    let mut command = if media {
        let mut open = Command::new("open");
        open.args(["-a", "QuickTime Player"]);
        open
    } else {
        let mut qlmanage = Command::new("qlmanage");
        qlmanage.arg("-p");
        qlmanage
    };
    match command
        .arg(&path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        // Reap the panel's process when it closes.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => log::warn!("Could not Quick Look {}: {error}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_never_offered_to_open() {
        for name in [
            "Tool.app",
            "setup.EXE",
            "build.sh",
            "run.command",
            "fix.reg",
        ] {
            assert!(runs_code(Path::new(name)), "{name}");
        }
        for name in ["trip.mov", "song.mp3", "page.html", "photo.png", "Movies"] {
            assert!(!runs_code(Path::new(name)), "{name}");
        }
    }
}
