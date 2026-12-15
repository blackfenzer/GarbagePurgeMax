//! Check for updates and, on a second click, install them. Nothing happens without a click:
//! the check asks GitHub where the "latest release" page redirects and compares that tag
//! with this build. An installed app can then update itself: it downloads its own file from
//! that release plus the release's signed checksum list, checks the signature against the
//! public key built in here and the file's SHA-256 against the list, and only then runs the
//! Windows setup silently or swaps in the new macOS app, and restarts. A portable or
//! development build opens the release page instead. Uses the system `curl` (built into
//! macOS and Windows 10/11) instead of an HTTP library.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, StatefulInteractiveElement as _, Task,
};
use sha2::{Digest as _, Sha256};

use super::Workspace;
use super::ui::{self, Variant};

const RELEASES: &str = "https://github.com/blackfenzer/GarbagePurgeMax/releases";
const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The Ed25519 public key whose private half signs each release's checksum list in the
/// release workflow (the `UPDATE_SIGNING_KEY` secret). Changing it means older apps can no
/// longer update themselves.
const UPDATE_PUBLIC_KEY: [u8; 32] = [
    0x03, 0x22, 0x3e, 0xa6, 0xc3, 0x16, 0x5b, 0x49, 0x71, 0xe0, 0x41, 0x66, 0xb4, 0xe7, 0x54, 0xc8,
    0xd8, 0x34, 0x72, 0xc8, 0x92, 0xe3, 0xc1, 0x76, 0x32, 0xc5, 0x51, 0x7c, 0x1e, 0xce, 0x55, 0x50,
];

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(String),
    /// Downloading, verifying or installing this version.
    Updating(String),
    Failed(String),
}

#[derive(Default)]
pub(super) struct UpdateCheck {
    state: State,
    request: Option<Task<()>>,
}

impl UpdateCheck {
    /// The Settings dialog's update control. A click checks (again); once a newer version is
    /// found, a click installs it, or opens the release page when this build cannot.
    pub(super) fn view(&self, cx: &Context<Workspace>) -> AnyElement {
        let (label, enabled) = match &self.state {
            State::Idle => ("Check for updates".to_string(), true),
            State::Checking => ("Checking…".to_string(), false),
            State::UpToDate => ("Up to date ✓".to_string(), true),
            State::Updating(version) => (format!("Updating to {version}…"), false),
            State::Failed(_) => ("Update failed · retry".to_string(), true),
            State::Available(version) => {
                let version = version.clone();
                return match Install::this_build() {
                    Some(_) => ui::button(
                        "install-update",
                        format!("Update to {version}"),
                        Variant::Primary,
                        true,
                        true,
                    )
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.update.install(version.clone(), cx);
                    }))
                    .into_any_element(),
                    None => {
                        let url = format!("{RELEASES}/tag/v{version}");
                        ui::button(
                            "get-update",
                            format!("Get {version}"),
                            Variant::Primary,
                            true,
                            true,
                        )
                        .on_click(move |_, _, cx| cx.open_url(&url))
                        .into_any_element()
                    }
                };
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

    /// Downloads, verifies and installs `version`, then quits so the new version can start.
    fn install(&mut self, version: String, cx: &mut Context<Workspace>) {
        let Some(install) = Install::this_build() else {
            return;
        };
        self.state = State::Updating(version.clone());
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move { download_and_install(&install, &version) })
                .await;
            let _ = workspace.update(cx, |workspace, cx| match result {
                // The installer or the relaunch helper takes over from here.
                Ok(()) => cx.quit(),
                Err(error) => {
                    workspace.update.state = State::Failed(format!(
                        "{error} Nothing was changed; you can download the update from GitHub."
                    ));
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }
}

/// How this build was installed, if it can update itself.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Install {
    /// Installed by the Windows setup, which can upgrade itself in place.
    WindowsSetup,
    /// A macOS app bundle at this path.
    MacBundle(PathBuf),
}

impl Install {
    fn this_build() -> Option<Self> {
        if cfg!(debug_assertions) {
            return None;
        }
        let executable = std::env::current_exe().ok()?;
        if cfg!(windows) {
            // The setup leaves its uninstaller beside the app; a portable copy has none.
            let folder = executable.parent()?;
            return folder
                .join("unins000.exe")
                .is_file()
                .then_some(Self::WindowsSetup);
        }
        if cfg!(target_os = "macos") {
            return app_bundle(&executable).map(Self::MacBundle);
        }
        None
    }

    /// This build's download in a release.
    fn asset(&self, version: &str) -> String {
        match self {
            Self::WindowsSetup => {
                let arch = if cfg!(target_arch = "aarch64") {
                    "arm64"
                } else {
                    "x64"
                };
                format!("Storage-Clinic-{version}-windows-{arch}-setup.exe")
            }
            Self::MacBundle(_) => format!("Storage-Clinic-{version}-macos-arm64.zip"),
        }
    }
}

/// The `.app` folder holding `executable`, as in `Storage Clinic.app/Contents/MacOS/…`.
/// The app is now called Clinical, but the download names, the bundle folder and the
/// checksum list's first line keep Storage Clinic: installed copies' updaters look for
/// exactly those, so renaming them would break their next update.
fn app_bundle(executable: &Path) -> Option<PathBuf> {
    executable
        .ancestors()
        .find(|folder| {
            folder
                .extension()
                .is_some_and(|extension| extension == "app")
        })
        .map(Path::to_path_buf)
}

fn download_and_install(install: &Install, version: &str) -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!("storage-clinic-update-{version}"));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder)
        .map_err(|error| format!("Could not make {}: {error}", folder.display()))?;
    let asset = install.asset(version);
    let manifest = format!("Storage-Clinic-{version}-checksums.txt");
    let signature = format!("{manifest}.sig");
    for name in [&manifest, &signature, &asset] {
        download(
            &format!("{RELEASES}/download/v{version}/{name}"),
            &folder.join(name),
        )?;
    }
    let read = |name: &str| {
        fs::read(folder.join(name)).map_err(|error| format!("Could not read {name}: {error}"))
    };
    let expected = verified_checksum(
        &read(&manifest)?,
        &read(&signature)?,
        &UPDATE_PUBLIC_KEY,
        version,
        &asset,
    )?;
    let actual = sha256_file(&folder.join(&asset))
        .map_err(|error| format!("Could not read the download: {error}"))?;
    if actual != expected {
        return Err("The download does not match its signed checksum.".into());
    }
    match install {
        Install::WindowsSetup => run_setup(&folder.join(&asset)),
        Install::MacBundle(bundle) => {
            let old = swap_bundle(&folder.join(&asset), bundle)?;
            relaunch_after_exit(&old, bundle)
        }
    }
}

/// Checks the release's checksum list against its signature, then returns `asset`'s
/// SHA-256 from it. The list names its version, so a list from another release is refused.
fn verified_checksum(
    manifest: &[u8],
    signature: &[u8],
    public_key: &[u8; 32],
    version: &str,
    asset: &str,
) -> Result<String, String> {
    let signature = ed25519_compact::Signature::from_slice(signature)
        .map_err(|_| "The update's signature is malformed.".to_string())?;
    ed25519_compact::PublicKey::new(*public_key)
        .verify(manifest, &signature)
        .map_err(|_| "The update's signature does not match; it was not installed.".to_string())?;
    let manifest = std::str::from_utf8(manifest)
        .map_err(|_| "The update's checksum list is not text.".to_string())?;
    let mut lines = manifest.lines();
    if lines.next() != Some(format!("Storage Clinic {version}").as_str()) {
        return Err(format!("The checksum list is not for version {version}."));
    }
    lines
        .filter_map(|line| line.split_once("  "))
        .find(|(_, name)| *name == asset)
        .map(|(hash, _)| hash.to_ascii_lowercase())
        .filter(|hash| hash.len() == 64 && hash.chars().all(|digit| digit.is_ascii_hexdigit()))
        .ok_or_else(|| format!("The checksum list does not include {asset}."))
}

fn sha256_file(path: &Path) -> io::Result<String> {
    let mut hasher = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

/// Runs the downloaded setup without questions. It closes this app, upgrades it in place
/// (same folder, shortcuts and choices) and starts the new version.
fn run_setup(setup: &Path) -> Result<(), String> {
    Command::new(setup)
        .args([
            "/SILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/CLOSEAPPLICATIONS",
        ])
        .spawn()
        .map(drop)
        .map_err(|error| format!("Could not start the setup: {error}"))
}

/// Unpacks the new app beside the running one and swaps the two folders. Returns where the
/// old app now is; on any failure the old app stays in place.
fn swap_bundle(zip: &Path, bundle: &Path) -> Result<PathBuf, String> {
    let parent = bundle.parent().ok_or("The app has no parent folder.")?;
    let staging = parent.join(".Storage Clinic update");
    let old = parent.join(".Storage Clinic previous.app");
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&old);
    let unpacked = Command::new("ditto")
        .args(["-x", "-k"])
        .arg(zip)
        .arg(&staging)
        .status()
        .map_err(|error| format!("Could not unpack the update: {error}"))?;
    let new_app = staging.join("Storage Clinic.app");
    if !unpacked.success() || !new_app.join("Contents/MacOS").is_dir() {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!(
            "Could not unpack the update into {}; the folder may not be writable.",
            parent.display()
        ));
    }
    fs::rename(bundle, &old)
        .map_err(|error| format!("Could not move the old app aside: {error}"))?;
    if let Err(error) = fs::rename(&new_app, bundle) {
        // Put the running app back where it was.
        let _ = fs::rename(&old, bundle);
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("Could not move the new app into place: {error}"));
    }
    let _ = fs::remove_dir_all(&staging);
    Ok(old)
}

/// Starts a helper that waits for this app to quit, removes the old copy and opens the new.
fn relaunch_after_exit(old: &Path, bundle: &Path) -> Result<(), String> {
    Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; rm -rf "$2"; open "$3""#)
        .arg("relaunch")
        .arg(std::process::id().to_string())
        .arg(old)
        .arg(bundle)
        .spawn()
        .map(drop)
        .map_err(|error| format!("Could not schedule the restart: {error}"))
}

fn download(url: &str, file: &Path) -> Result<(), String> {
    let mut command = curl();
    command.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--max-time",
        "900",
    ]);
    command.arg("--output").arg(file).arg(url);
    let output = command
        .output()
        .map_err(|error| format!("Could not run curl: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Could not download {url}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn curl() -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new("curl");
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: no console flashes up behind the app.
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Where `/releases/latest` redirects, such as `.../releases/tag/v0.4.1`.
fn latest_release_url() -> Result<String, String> {
    let discard = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut command = curl();
    command.args(["--silent", "--show-error", "--head", "--max-time", "15"]);
    command.args(["--output", discard, "--write-out", "%{redirect_url}"]);
    command.arg(format!("{RELEASES}/latest"));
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

    fn bytes<const N: usize>(hex: &str) -> [u8; N] {
        let mut out = [0; N];
        for (index, byte) in out.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).unwrap();
        }
        out
    }

    /// Signed by `openssl pkeyutl -sign -rawin` with a throwaway Ed25519 key, exactly as the
    /// release workflow signs, so this also checks that the two agree.
    const FIXTURE_KEY: &str = "cbfea1f7a35479ad5a7dc1c5ca4ae897efaf83a6bc949663fe7d69eb3ed758b6";
    const FIXTURE_SIGNATURE: &str = "5693eaa1391ced7a02d4e7d3eacb8ae06725b52920562c0f56d7b801afc1899eb1b29fec986c2e1816ec781362163501df87dfaa547203a215488d81cc8f7301";
    const FIXTURE_MANIFEST: &str = "Storage Clinic 9.9.9\n239f59ed55e737c77147cf55ad0c1b030b6d7ee748a7426952f9b852d5a935e5  Storage-Clinic-9.9.9-macos-arm64.zip\n";
    const ZIP: &str = "Storage-Clinic-9.9.9-macos-arm64.zip";

    #[test]
    fn accepts_only_a_correctly_signed_checksum_for_this_version() {
        let key = bytes::<32>(FIXTURE_KEY);
        let signature = bytes::<64>(FIXTURE_SIGNATURE);
        let manifest = FIXTURE_MANIFEST.as_bytes();
        assert_eq!(
            verified_checksum(manifest, &signature, &key, "9.9.9", ZIP).as_deref(),
            Ok("239f59ed55e737c77147cf55ad0c1b030b6d7ee748a7426952f9b852d5a935e5"),
        );
        // Another version's list, a file it does not name, a tampered list, the wrong key
        // and a cut signature are all refused.
        assert!(verified_checksum(manifest, &signature, &key, "9.9.10", ZIP).is_err());
        assert!(verified_checksum(manifest, &signature, &key, "9.9.9", "other.exe").is_err());
        let tampered = FIXTURE_MANIFEST.replace("239f", "000f");
        assert!(verified_checksum(tampered.as_bytes(), &signature, &key, "9.9.9", ZIP).is_err());
        assert!(verified_checksum(manifest, &signature, &UPDATE_PUBLIC_KEY, "9.9.9", ZIP).is_err());
        assert!(verified_checksum(manifest, &signature[..63], &key, "9.9.9", ZIP).is_err());
    }

    #[test]
    fn hashes_files_and_finds_bundles() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let file = folder.path().join("payload");
        fs::write(&file, b"payload")?;
        assert_eq!(
            sha256_file(&file)?,
            "239f59ed55e737c77147cf55ad0c1b030b6d7ee748a7426952f9b852d5a935e5"
        );
        let executable =
            Path::new("/Applications/Storage Clinic.app/Contents/MacOS/storage-clinic");
        assert_eq!(
            app_bundle(executable),
            Some(PathBuf::from("/Applications/Storage Clinic.app"))
        );
        assert_eq!(app_bundle(Path::new("/usr/local/bin/storage-clinic")), None);
        assert_eq!(
            Install::MacBundle(PathBuf::new()).asset("1.2.3"),
            "Storage-Clinic-1.2.3-macos-arm64.zip"
        );
        assert!(Install::WindowsSetup.asset("1.2.3").ends_with("-setup.exe"));
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn swaps_in_the_new_app_and_keeps_the_old_one_aside() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let applications = folder.path().join("Applications");
        let bundle = applications.join("Storage Clinic.app");
        fs::create_dir_all(bundle.join("Contents/MacOS"))?;
        fs::write(bundle.join("Contents/MacOS/storage-clinic"), b"old")?;
        // A release ZIP: the app plus the package manifest beside it.
        let release = folder.path().join("release");
        fs::create_dir_all(release.join("Storage Clinic.app/Contents/MacOS"))?;
        fs::write(
            release.join("Storage Clinic.app/Contents/MacOS/storage-clinic"),
            b"new",
        )?;
        fs::write(release.join("manifest.json"), b"{}")?;
        let zip = folder.path().join("update.zip");
        let zipped = Command::new("ditto")
            .args(["-c", "-k"])
            .arg(&release)
            .arg(&zip)
            .status()?;
        assert!(zipped.success());

        let old = swap_bundle(&zip, &bundle).map_err(io::Error::other)?;
        assert_eq!(
            fs::read(bundle.join("Contents/MacOS/storage-clinic"))?,
            b"new"
        );
        assert_eq!(fs::read(old.join("Contents/MacOS/storage-clinic"))?, b"old");
        assert!(!applications.join(".Storage Clinic update").exists());

        // A ZIP without the app changes nothing.
        let broken = folder.path().join("broken.zip");
        fs::write(&broken, b"not a zip")?;
        assert!(swap_bundle(&broken, &bundle).is_err());
        assert_eq!(
            fs::read(bundle.join("Contents/MacOS/storage-clinic"))?,
            b"new"
        );
        Ok(())
    }
}
