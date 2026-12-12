//! Show in Finder/Explorer, Open, and Quick Look for a scanned file or folder. Each hands
//! the path to the operating system, so previews use the apps the user already has. Nothing
//! here changes a file, but Open can run one, so code is only ever revealed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, AppContext as _, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    Stateful, StatefulInteractiveElement as _, Styled as _, div, px,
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

/// The same buttons, for callers that add their own to the row. While one of them hands
/// `path` to another app, that button spins and all three wait.
pub(super) fn icon_buttons(id: &'static str, path: &Path) -> Vec<Stateful<Div>> {
    let runs_code = runs_code(path);
    let busy = launching();
    let spinning = |launch: Launch| busy.as_ref() == Some(&(launch, path.to_path_buf()));
    let action = |index: usize, launch: Launch, icon: IconName, tint: Tint, label: &'static str| {
        if spinning(launch) {
            let (ink, _) = tint.colors();
            return tinted(
                (id, index),
                tint,
                Spinner::new().small().color(ui::color(ink)),
                label,
            )
            .cursor_default();
        }
        let button = icon_button((id, index), icon, tint, label);
        if busy.is_some() {
            button.opacity(0.45).cursor_default()
        } else {
            button
        }
    };
    let open = path.to_path_buf();
    let reveal = path.to_path_buf();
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
        action(1, Launch::Open, IconName::ExternalLink, Tint::Go, "Open")
            .on_click(move |_, _, cx| open_unless_executable(open.clone(), cx))
    };
    let mut buttons = vec![
        open_button,
        action(
            0,
            Launch::Reveal,
            IconName::FolderOpen,
            Tint::Place,
            REVEAL_LABEL,
        )
        .on_click(move |_, _, cx| reveal_in_files(reveal.clone(), cx)),
    ];
    if cfg!(target_os = "macos") {
        buttons.push(
            action(
                2,
                Launch::QuickLook,
                IconName::Eye,
                Tint::Preview,
                "Quick Look",
            )
            .on_click(move |_, _, cx| quick_look(look.clone(), cx)),
        );
    }
    buttons
}

/// Which hand-off is starting another app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Launch {
    Open,
    Reveal,
    QuickLook,
}

/// The hand-off in progress, if any: the buttons read it as they render.
static LAUNCHING: Mutex<Option<(Launch, PathBuf)>> = Mutex::new(None);

/// A short spin even when the other app answers at once, so a click always shows it landed.
const MIN_SPIN: Duration = Duration::from_millis(450);
/// The longest a button waits for the other app; past this it frees up again.
const MAX_WAIT: Duration = Duration::from_secs(8);

fn launching() -> Option<(Launch, PathBuf)> {
    LAUNCHING
        .lock()
        .ok()
        .and_then(|launching| launching.clone())
}

/// Hands `path` to another app on a background thread. `hand_off` returns once that app has
/// it, and its button spins until then. A click while one runs is ignored, so starting a
/// slow app many times over is not possible.
fn launch(
    cx: &mut App,
    launch: Launch,
    path: PathBuf,
    hand_off: impl FnOnce(&Path) + Send + 'static,
) {
    {
        let Ok(mut launching) = LAUNCHING.lock() else {
            return;
        };
        if launching.is_some() {
            return;
        }
        *launching = Some((launch, path.clone()));
    }
    cx.refresh_windows();
    let work = cx.background_spawn(async move {
        let started = Instant::now();
        hand_off(&path);
        if let Some(rest) = MIN_SPIN.checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    });
    cx.spawn(async move |cx| {
        work.await;
        if let Ok(mut launching) = LAUNCHING.lock() {
            *launching = None;
        }
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

/// Runs `command` and waits until it exits or `MAX_WAIT` passes; a process that keeps
/// running (a preview panel) is reaped on its own thread.
fn run_and_wait(mut command: Command, what: &str, path: &Path) {
    let child = command.stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            log::warn!("Could not {what} {}: {error}", path.display());
            return;
        }
    };
    let started = Instant::now();
    while started.elapsed() < MAX_WAIT {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    std::thread::spawn(move || child.wait());
}

/// Shows `path` selected in Finder or Explorer.
fn reveal_in_files(path: PathBuf, cx: &mut App) {
    if cfg!(target_os = "macos") {
        // `open -R` returns once Finder has the window up.
        launch(cx, Launch::Reveal, path, |path| {
            let mut command = Command::new("open");
            command.arg("-R").arg(path);
            run_and_wait(command, "reveal", path);
        });
    } else {
        // Explorer gives no signal, so the button spins while it usually starts.
        cx.reveal_path(&path);
        launch(cx, Launch::Reveal, path, |_| {
            std::thread::sleep(Duration::from_millis(1200))
        });
    }
}

/// A 32 px tinted icon button whose tooltip names its action.
pub(super) fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    tint: Tint,
    tooltip: &'static str,
) -> Stateful<Div> {
    tinted(id, tint, Icon::new(icon).small(), tooltip)
        .cursor_pointer()
        .hover(move |button| button.border_1().border_color(ui::color(tint.colors().0)))
}

/// The tinted square every action button shares, around `content`.
fn tinted(
    id: impl Into<ElementId>,
    tint: Tint,
    content: impl IntoElement,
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
            .child(content),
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
fn open_unless_executable(path: PathBuf, cx: &mut App) {
    if is_executable(&path) {
        log::info!("Revealing {} instead of running it", path.display());
        reveal_in_files(path, cx);
    } else if cfg!(target_os = "macos") {
        // `open` returns once the default app has started and has the file.
        launch(cx, Launch::Open, path, |path| {
            let mut command = Command::new("open");
            command.arg(path);
            run_and_wait(command, "open", path);
        });
    } else {
        cx.open_with_system(&path);
        launch(cx, Launch::Open, path, |_| {
            std::thread::sleep(Duration::from_millis(1500))
        });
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
fn quick_look(path: PathBuf, cx: &mut App) {
    if !path.is_absolute() {
        return;
    }
    launch(cx, Launch::QuickLook, path, |path| {
        // `qlmanage -p` aborts inside AVKit on movies (seen with .mp4 on macOS 27), so video
        // and audio preview in QuickTime Player instead, which only plays them.
        let media = matches!(scan_engine::file_type(path), "Video" | "Audio");
        let command = if media {
            let mut open = Command::new("open");
            open.args(["-a", "QuickTime Player"]).arg(path);
            open
        } else {
            // The panel's process lives until the panel closes; it usually shows within
            // about a second, which is how long the button spins.
            let mut qlmanage = Command::new("qlmanage");
            qlmanage.arg("-p").arg(path);
            match qlmanage.stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                Ok(mut child) => {
                    std::thread::sleep(Duration::from_millis(1100));
                    std::thread::spawn(move || child.wait());
                }
                Err(error) => log::warn!("Could not Quick Look {}: {error}", path.display()),
            }
            return;
        };
        run_and_wait(command, "preview", path);
    });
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
