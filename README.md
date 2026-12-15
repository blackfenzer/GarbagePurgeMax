<div align="center">

<img src="apps/desktop/assets/icon/icon.svg" width="112" alt="Clinical icon">

<h1>Clinical</h1>

<p><b>See what fills your disk. Clean it up without the fear. Or just ask Claude.</b><br>
A fast, native disk-space analyzer for macOS and Windows that finds the waste, shows its evidence,<br>and never deletes anything on its own.</p>

<p>
<a href="https://github.com/blackfenzer/GarbagePurgeMax/releases/latest"><img src="https://img.shields.io/github/v/release/blackfenzer/GarbagePurgeMax?style=flat-square&label=download&color=8b5cf6" alt="Latest release"></a>
<img src="https://img.shields.io/badge/macOS-Apple%20Silicon-111?style=flat-square&logo=apple" alt="macOS Apple Silicon">
<img src="https://img.shields.io/badge/Windows-x64%20%7C%20ARM64-0078D4?style=flat-square" alt="Windows x64 and ARM64">
<img src="https://img.shields.io/badge/Claude-MCP-d97757?style=flat-square" alt="Works with Claude through MCP">
<img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20GPUI-dea584?style=flat-square&logo=rust" alt="Built with Rust and GPUI">
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-22c55e?style=flat-square" alt="MIT licence"></a>
</p>

<p>
<a href="#download">Download</a> ·
<a href="#why-clinical">Why Clinical</a> ·
<a href="#features">Features</a> ·
<a href="#ask-claude">Ask Claude</a> ·
<a href="#safe-by-design">Safety</a> ·
<a href="#faq">FAQ</a> ·
<a href="CHANGELOG.md">Changelog</a>
</p>

<img src="docs/screenshots/space.png" alt="The Space tab: a 78.7 GiB home folder of 2,901 files as a nested treemap of movies, downloads, music, photos, games, documents, code and caches" width="900">

</div>

## Why Clinical

Disk tools usually make you choose. Some draw a pretty map and leave the risky part to you. Others offer one big **Clean** button you have to trust blindly. Clinical gives you both halves, and makes the second one safe:

- 🗺️ **See everything at once.** A deep treemap down to single files, a size bar against the whole disk, and a fast, sortable table. A 100,000-file folder is indexed in about 4 seconds.
- 🔎 **Find real waste, with proof.** Exact duplicates are confirmed byte for byte, look-alike photos are shown side by side, and stale downloads, old installers and incomplete downloads are found by rule. Every finding says *why* it's there.
- ↩️ **Undo anything.** Nothing is ever deleted outright. Files go to the Trash or Recycle Bin, every move is journaled, and **History** puts them back.
- 🤖 **Ask Claude about your disk.** Through MCP, Claude can read your scans, point at files in the app with a note, and line up a cleanup for you to approve. It's off until you switch it on.
- 🪶 **Native, light and private.** Rust and GPUI, not a web view. It works offline, keeps everything in a local database, and uploads nothing.

### How it compares

| | **Clinical** | WizTree | WinDirStat | DaisyDisk | czkawka |
| --- | :---: | :---: | :---: | :---: | :---: |
| Runs on macOS **and** Windows | ✅ | Windows | Windows | macOS | ✅ |
| Map of the whole folder | ✅ Treemap | ✅ Treemap | ✅ Treemap | ✅ Sunburst | — |
| Finds look-alike photos, not just exact copies | ✅ | — | — | — | ✅ |
| Explains each finding (hash, bits that differ, age, rule) | ✅ | — | — | — | Partly |
| Rechecks every item right before it moves | ✅ | — | — | — | — |
| Restores moved files from the app's own history | ✅ | — | — | — | — |
| Ask an AI assistant about your disk (MCP) | ✅ | — | — | — | — |
| Free and open source | ✅ MIT | Free, closed | ✅ GPL | Paid | ✅ MIT |

<sub>Based on each app's publicly documented features at the time of writing. Spotted something out of date? Please open an issue.</sub>

## Features

### 🗺️ Space: see where it all went

<table>
<tr>
<td width="50%"><img src="docs/screenshots/search.png" alt="Searching the map: two matching videos stay lit while everything else dims"></td>
<td width="50%"><img src="docs/screenshots/space-photos.png" alt="Drilled into Pictures: the Camera Roll by year, month and single photos"></td>
</tr>
<tr>
<td><b>Search lights it up.</b> Every folder is a box sized by what it holds and coloured by file type. Search, and only the matches stay lit, however deep they are.</td>
<td><b>Down to every file.</b> Click into Pictures and the Camera Roll opens by year, then month, then each photo as its own box.</td>
</tr>
</table>

Search with <kbd>⌘K</kbd> / <kbd>Ctrl K</kbd>. The files table has columns, type and age filters, sorting and CSV export. It scrolls sideways with a plain mouse too (Shift+wheel or the scrollbar).

### 🧹 Clean up: findings you can act on

<img src="docs/screenshots/duplicates.png" alt="Exact duplicates: two identical copies of a 1.7 GiB video, the oldest kept and the copy queued" width="100%">

Findings come in groups: **exact duplicates**, **similar images**, empty files and folders, temporary files, incomplete downloads, old installers, archives and stale downloads. Tick a group to keep the oldest copy and queue the rest, or pick a different one with **Keep**. The queue shows exactly what will move and how much space it frees, and **Clear all** empties it in one click.

<table>
<tr>
<td width="50%"><img src="docs/screenshots/similar-images.png" alt="Similar images: two look-alike holiday photos with thumbnails and the number of differing bits"></td>
<td width="50%"><img src="docs/screenshots/trash-preview.png" alt="Move to Trash preview for a folder: size, file count, risk and the largest files inside"></td>
</tr>
<tr>
<td><b>Similar images.</b> Look-alike photos (resized or re-edited copies) side by side, so you compare before anything moves. The largest is kept by default.</td>
<td><b>Look before it moves.</b> Moving a folder first shows its size, its largest files and a risk label. If anything changes in the meantime, nothing moves.</td>
</tr>
</table>

### 🤖 Ask Claude

<img src="docs/screenshots/claude.png" alt="Claude pointing at a 5.9 GiB photo backup in the app, with its note shown above the file's details" width="100%">

Connect Claude Code and talk about your disk in plain words: *"What's taking space in Downloads?"*, *"Show me the biggest old files"*, *"Queue the duplicate videos."* Claude reads your saved scans, **opens files in the Space Map with a note** (as above), searches, and starts scans or the image check.

Cleanup stays in your hands: Claude can only **queue** items, each one tagged with its reason. It moves them to the Trash only after you say yes in the conversation. Your words are logged, every item is rechecked first, and everything can be restored from History.

```sh
cargo install --locked --path apps/clinical-mcp   # once: the MCP server
claude mcp add clinical clinical-mcp              # register it with Claude Code
```

Then in Clinical, turn on **Settings → Claude (MCP) → Let Claude connect**. See [Claude through MCP](docs/ai-mcp.md) for how it works and what it can't do.

### 🕰️ History: every scan and every move

<img src="docs/screenshots/history.png" alt="History: past scans grouped by month with filters for month, folder and file type" width="100%">

Past scans are grouped by month, with filters for date range, folder and file type. Reopen any scan, scan the same folder again, or restore what you moved.

### And more

- **Smart scope.** Broad scans skip `node_modules`, build output and Git object stores. Installed games (Steam, Epic, GOG, Unity, Unreal and visual novel engines), app bundles and system folders are sized but never read for duplicates, which keeps game drives fast.
- **Fast on big disks.** Folders are listed on several threads (Settings → Scan threads), and photos are fingerprinted from a reduced-size decode.
- **Developer caches.** npm, Cargo, Gradle, pip, Go, Homebrew, Xcode and more, so you know what can be rebuilt.
- **Background analysis.** The duplicate and look-alike check runs after the scan, shows live progress, and can be stopped at any time.
- **Quick actions.** Open, Reveal in Finder or Explorer, and Quick Look (it plays video and audio too).
- **Signed one-click updates.** Check for updates in Settings, then **Update** downloads the new version, verifies its signature, installs it and reopens the app. Nothing downloads until you click.

## Download

| Platform | Download | Notes |
| --- | --- | --- |
| **macOS** (Apple Silicon) | [`Storage-Clinic-<version>-macos-arm64.dmg`](https://github.com/blackfenzer/GarbagePurgeMax/releases/latest) | Open it and drag the app to Applications. macOS 15 or later. |
| **Windows** x64 | [`…-windows-x64-setup.exe`](https://github.com/blackfenzer/GarbagePurgeMax/releases/latest) | Per-user installer: Start menu entry, optional desktop shortcut, uninstaller, no admin prompt. |
| **Windows** x64, portable | [`…-windows-x64.exe`](https://github.com/blackfenzer/GarbagePurgeMax/releases/latest) | A single file. Run it from anywhere. |
| **Windows** on ARM | [`…-windows-arm64-setup.exe`](https://github.com/blackfenzer/GarbagePurgeMax/releases/latest) | For Snapdragon PCs. Most Windows PCs are x64. |

> [!NOTE]
> The builds are not code-signed yet, so the OS warns before the first launch.
> **macOS:** right-click the app and choose **Open**, or use *System Settings → Privacy & Security → Open Anyway*.
> **Windows:** in the SmartScreen dialog, click **More info → Run anyway**.

On first open, the app asks you to accept its terms of use.

## Safe by design

Clinical is built so that a mis-click can't cost you a file:

1. **Scans are read-only.** Scanning and analysis never change, move or delete anything.
2. **Nothing moves until you confirm.** Cleanup is a queue you review, followed by an explicit **Move to Trash** confirmation.
3. **Fresh evidence.** Every item is checked again right before it moves. If it changed, it is skipped.
4. **Recoverable.** Items go to the Trash or Recycle Bin, never straight to deletion, and the app never empties the Trash. Every move is journaled, and restoring never overwrites an existing file.
5. **Guard rails.** Protected system locations, hard-linked files, cloud placeholders, your exclusions and the app's own data are refused.

Details are in [cleanup and recovery](docs/cleanup-recovery.md).

## FAQ

<details>
<summary><b>Does it free space right away?</b></summary>

Moving to the Trash frees space once the Trash is emptied, which is up to you. The app shows logical sizes and is careful not to promise more space than you will actually get back, for example with hard links or files already in the cloud.
</details>

<details>
<summary><b>Are "similar images" duplicates?</b></summary>

No. They look alike, judged by a 64-bit difference hash, but they are not byte-identical. That's why they are labelled **Check** and shown side by side. Heavy crops, mirrored or rotated copies, and HEIC or RAW photos aren't matched.
</details>

<details>
<summary><b>Where is my data stored? Does anything leave my computer?</b></summary>

Scan history is a local SQLite database in `~/Library/Application Support/Storage Clinic` on macOS, or `%LOCALAPPDATA%\Storage Clinic` on Windows (the folder keeps the app's former name, Storage Clinic). Nothing is uploaded. The only network requests are **Check for updates** and **Update**, and only when you click them. If you connect Claude, the file names and sizes it looks up go into your Claude conversation; that is off until you turn it on.
</details>

<details>
<summary><b>How do updates work? Are they safe?</b></summary>

When you click **Check for updates**, the app asks GitHub for the latest release. If it's newer, **Update to x.y.z** downloads only the file for your computer, plus a checksum list signed by the release workflow. The app checks that signature against the public key built into it, and the file against the list. It installs only if both match: on Windows it runs the setup silently, on macOS it swaps the app in place, then it reopens. Your scans and settings stay where they are. Portable `.exe` and development builds open the release page instead.
</details>

<details>
<summary><b>How fast is it?</b></summary>

On an Apple Silicon Mac, 100,000 files are indexed in about 3.6 s with around 17 MiB of memory. See [benchmarks](docs/benchmarks.md) for the method and the limits.
</details>

## Build from source

You need stable Rust from [rustup](https://rustup.rs/) (GPUI Kit's baseline is 1.92), plus:

- **macOS:** the Xcode Command Line Tools.
- **Windows:** the MSVC toolchain, Visual Studio 2022 C++ Build Tools with a Windows SDK, and CMake.

```sh
cargo run --locked -p storage-clinic      # run the app
cargo test --locked --workspace           # run the tests
# off-screen UI check with screenshots in target/ui-smoke (macOS)
cargo test --locked -p storage-clinic --features ui-smoke --test ui_smoke
```

Pushing a `v*` tag runs [the release workflow](.github/workflows/release.yml), which builds the DMG, the installers and the portable executables. See [release checks](docs/release.md).

<details>
<summary><b>Project layout</b></summary>

| Path | What lives there |
| --- | --- |
| [`apps/desktop`](apps/desktop) | The GPUI app: windows, tabs, jobs and views |
| [`crates/scan-engine`](crates/scan-engine) | Streaming filesystem scan, hashing and image similarity, with no UI |
| [`crates/cleanup-engine`](crates/cleanup-engine) | Evidence checks, native Trash moves and no-overwrite restores |
| [`crates/scan-store`](crates/scan-store) | SQLite schema, scan writes and paged queries |
| [`docs/`](docs) | [Architecture](docs/architecture.md), [tasks](docs/tasks.md), [progress](docs/progress.md), [benchmarks](docs/benchmarks.md) |

[`AGENTS.md`](AGENTS.md) documents folder ownership and coding guidelines.
</details>

The screenshots above come from a demo home folder of about 2,900 sparse files (78.7 GiB on screen, a few hundred kilobytes on disk). To regenerate them, run the UI smoke binary with `STORAGE_CLINIC_SHOWCASE=/Users/Shared/maya`; see [`showcase.rs`](apps/desktop/src/workspace/ui_smoke/showcase.rs).

## Credits

Built with [GPUI](https://www.gpui.rs/) via GPUI Kit. The type is GitHub's [Monaspace](https://monaspace.githubnext.com/): Argon for text, Radon for headings and big figures, Krypton for the Space Map, and Neon for file paths (SIL OFL 1.1, licence in `apps/desktop/assets/fonts/`). File-type icons are from [Material Icon Theme](https://github.com/material-extensions/vscode-material-icon-theme) (MIT, licence in `apps/desktop/assets/file-icons/`). Interface icons are [Lucide](https://lucide.dev/).

## License

Clinical is released under the [MIT License](LICENSE). Bundled fonts and icons keep their own licences, listed above.
