//! Show in Finder/Explorer, Open, and Quick Look for a scanned file or folder. Each hands
//! the path to the operating system, so previews use the apps the user already has. Nothing
//! here changes a file, but Open can run one, so code is only ever revealed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gpui_kit::component::button::Button;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, Div, ParentElement as _, Styled as _, div};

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

/// The buttons for `path`; `id` keeps their element ids distinct between views.
pub(super) fn buttons(id: &'static str, path: &Path) -> Div {
    let runs_code = runs_code(path);
    let reveal = path.to_path_buf();
    let open = path.to_path_buf();
    let look = path.to_path_buf();
    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .child(
            Button::new((id, 0usize))
                .small()
                .outline()
                .label(REVEAL_LABEL)
                .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
        )
        .child(
            Button::new((id, 1usize))
                .small()
                .outline()
                .label(if runs_code {
                    "Open (runs code)"
                } else {
                    "Open"
                })
                .disabled(runs_code)
                .on_click(move |_, _, cx| open_unless_executable(&open, cx)),
        )
        .when(cfg!(target_os = "macos"), |row| {
            row.child(
                Button::new((id, 2usize))
                    .small()
                    .outline()
                    .label("Quick Look")
                    .on_click(move |_, _, _| quick_look(look.clone())),
            )
        })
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
    match Command::new("qlmanage")
        .arg("-p")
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
