//! Check for updates. Only on a click: asks GitHub where the "latest release" page
//! redirects, compares that tag with this build, and links to the release page for download.
//! Uses the system `curl` (built into macOS and Windows 10/11) instead of an HTTP library.

use std::process::Command;

use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, StatefulInteractiveElement as _, Task,
};

use super::Workspace;
use super::ui::{self, Variant};

const RELEASES: &str = "https://github.com/blackfenzer/GarbagePurgeMax/releases";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(String),
    Failed(String),
}

#[derive(Default)]
pub(super) struct UpdateCheck {
    state: State,
    request: Option<Task<()>>,
}

impl UpdateCheck {
    /// The Settings dialog's update control. A click checks (again), or opens the release
    /// page once a newer version is found.
    pub(super) fn view(&self, cx: &Context<Workspace>) -> AnyElement {
        let (label, enabled) = match &self.state {
            State::Idle => ("Check for updates".to_string(), true),
            State::Checking => ("Checking…".to_string(), false),
            State::UpToDate => ("Up to date ✓".to_string(), true),
            State::Failed(_) => ("Check failed · retry".to_string(), true),
            State::Available(version) => {
                let url = format!("{RELEASES}/tag/v{version}");
                return ui::button(
                    "get-update",
                    format!("Get {version}"),
                    Variant::Primary,
                    true,
                    true,
                )
                .on_click(move |_, _, cx| cx.open_url(&url))
                .into_any_element();
            }
        };
        let button = ui::rainbow_button("check-for-updates", label, enabled, true);
        let button = match &self.state {
            State::Failed(error) => ui::with_tooltip(button, error.clone()),
            _ => button,
        };
        let button = if enabled {
            button.on_click(cx.listener(|workspace, _, _, cx| workspace.update.check(cx)))
        } else {
            button
        };
        ui::rainbow_ring(ui::CONTROL_RADIUS, button).into_any_element()
    }

    fn check(&mut self, cx: &mut Context<Workspace>) {
        self.state = State::Checking;
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx.background_spawn(async { latest_release_url() }).await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.update.state = match result {
                    Err(error) => State::Failed(error),
                    Ok(url) => match latest_version(&url) {
                        None => State::Failed(format!("Unexpected reply: {url}")),
                        Some(latest) if is_newer(latest, CURRENT) => {
                            State::Available(latest.to_owned())
                        }
                        Some(_) => State::UpToDate,
                    },
                };
                cx.notify();
            });
        }));
        cx.notify();
    }
}

/// Where `/releases/latest` redirects, such as `.../releases/tag/v0.4.1`.
fn latest_release_url() -> Result<String, String> {
    let discard = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut command = Command::new("curl");
    command.args(["--silent", "--show-error", "--head", "--max-time", "15"]);
    command.args(["--output", discard, "--write-out", "%{redirect_url}"]);
    command.arg(format!("{RELEASES}/latest"));
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: no console flashes up behind the app.
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    let output = command
        .output()
        .map_err(|error| format!("Could not run curl: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The version in a release tag URL, if it is plain `MAJOR.MINOR.PATCH` digits.
fn latest_version(url: &str) -> Option<&str> {
    let (_, version) = url.rsplit_once("/tag/v")?;
    let valid = version.split('.').count() == 3
        && version.split('.').all(|part| part.parse::<u64>().is_ok());
    valid.then_some(version)
}

fn is_newer(latest: &str, current: &str) -> bool {
    let parts = |version: &str| -> Vec<u64> {
        version
            .split('.')
            .map(|part| part.parse().unwrap_or(0))
            .collect()
    };
    parts(latest) > parts(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_compares_release_tags() {
        let url = "https://github.com/blackfenzer/GarbagePurgeMax/releases/tag/v0.10.0";
        assert_eq!(latest_version(url), Some("0.10.0"));
        assert_eq!(latest_version(RELEASES), None);
        assert_eq!(latest_version(&format!("{RELEASES}/tag/v1.0.0-beta")), None);
        assert_eq!(latest_version(&format!("{RELEASES}/tag/v1.0.0/../x")), None);
        assert!(is_newer("0.10.0", "0.4.1"));
        assert!(!is_newer("0.4.1", "0.4.1"));
        assert!(!is_newer("0.4.0", "0.4.1"));
    }
}
