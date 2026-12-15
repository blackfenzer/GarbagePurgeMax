//! README screenshots: scans a lifelike demo home folder and saves the main views.
//! Run with `STORAGE_CLINIC_SHOWCASE=<new folder>` beside the usual smoke variables, for
//! example `/Users/Shared/maya`, so paths in the shots look like a real home folder.
//! Large files are sparse, so the demo takes almost no disk space.

use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gpui::{AppContext as _, VisualTestAppContext, WindowHandle, px, size};

use super::super::clinical::Tab;
use super::super::review::ReviewKind;
use super::super::{Page, Workspace};
use super::{capture, ensure, settle};

const GB: u64 = 1_000_000_000;
const MB: u64 = 1_000_000;
const DAY: u64 = 86_400;

pub(super) fn run(root: &Path, shots: &Path) -> Result<(), Box<dyn Error>> {
    ensure(
        !root.exists(),
        "STORAGE_CLINIC_SHOWCASE names a folder that does not exist yet",
    )?;
    write_home(root)?;
    let root = root.canonicalize()?;
    fs::create_dir_all(shots)?;

    let platform = gpui_kit::platform::current_platform(false);
    let mut cx = VisualTestAppContext::with_asset_source(
        platform,
        std::sync::Arc::new(crate::assets::AppAssets),
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::assets::load_fonts(cx);
    });
    let window: WindowHandle<Workspace> = cx
        .open_offscreen_window(size(px(1280.0), px(820.0)), |window, cx| {
            cx.new(|cx| Workspace::new(window, cx))
        })?;
    settle(&mut cx);
    window.update(&mut cx, |workspace, _, cx| workspace.accept_terms(cx))?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("start.png"))?;

    // Two scans, so History has more than one row; the home folder is scanned last.
    for folder in [root.join("Downloads"), root.clone()] {
        window.update(&mut cx, |workspace, _, cx| workspace.scan_again(folder, cx))?;
        let mut finished = false;
        for _ in 0..600 {
            settle(&mut cx);
            if window.update(&mut cx, |workspace, _, _| {
                workspace.scan.active.is_none() && workspace.scan.analysis.is_none()
            })? {
                finished = true;
                break;
            }
        }
        ensure(finished, "the demo scan and its analysis finished")?;
    }
    window.update(&mut cx, |workspace, _, cx| {
        workspace.toast = None;
        workspace.open_tab(Tab::Space, cx);
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("space.png"))?;

    // Deep inside: years, then months, then each photo as its own box.
    window.update(&mut cx, |workspace, _, cx| {
        workspace
            .space_map
            .reveal(&root.join("Pictures/Camera Roll"), cx);
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("space-photos.png"))?;

    // Claude pointing at a file through MCP: the app opens it and shows the note.
    let backup = root.join("Downloads/Photos backup 2023.zip");
    window.update(&mut cx, |workspace, _, cx| {
        workspace.space_map.reveal(&backup, cx);
        workspace.ai_tour = Some((
            backup.clone(),
            "A 5.9 GiB zip of 2023's photos, last opened two years ago. Your Camera Roll \
             already holds 2023, so this is likely a spare copy. Want me to queue it?"
                .into(),
        ));
        cx.notify();
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("claude.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.ai_tour = None;
        workspace.space_map.reveal(&root, cx);
    })?;
    settle(&mut cx);

    window.update(&mut cx, |workspace, _, cx| {
        workspace.show_page(Page::SpaceMap);
        workspace.load_page(Page::SpaceMap, cx);
        workspace.space_map.search_for("kyoto");
        cx.notify();
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("search.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.space_map.search_for("");
        cx.notify();
    })?;

    for (kind, name) in [
        (ReviewKind::ExactDuplicates, "duplicates"),
        (ReviewKind::SimilarImages, "similar-images"),
    ] {
        window.update(&mut cx, |workspace, _, cx| {
            workspace.show_page(Page::Review);
            workspace.load_page(Page::Review, cx);
            workspace.review.show(kind, cx);
        })?;
        settle(&mut cx);
        let group = window.update(&mut cx, |workspace, _, _| workspace.review.first_group_id())?;
        ensure(group.is_some(), &format!("the demo has {name}"))?;
        window.update(&mut cx, |workspace, _, cx| {
            workspace.queue_duplicate_group(group.unwrap_or_default(), cx)
        })?;
        for _ in 0..20 {
            settle(&mut cx);
        }
        capture(&mut cx, window.into(), &shots.join(format!("{name}.png")))?;
    }
    window.update(&mut cx, |workspace, _, cx| {
        workspace.show_page(Page::Review);
        workspace.review.show(ReviewKind::CleanupCandidates, cx);
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("candidates.png"))?;

    window.update(&mut cx, |workspace, _, cx| {
        workspace.show_page(Page::History);
        workspace.load_page(Page::History, cx);
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("history.png"))?;

    // The Trash preview of a folder, never confirmed.
    window.update(&mut cx, |workspace, _, cx| {
        workspace.open_tab(Tab::Space, cx);
        if let Some(scan) = workspace.results.saved_scan().cloned() {
            workspace.ask_trash(scan, root.join("Downloads/Old installers"), cx);
        }
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("trash-preview.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.trash = None;
        workspace.settings_open = true;
        cx.notify();
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("settings.png"))?;
    Ok(())
}

/// A lifelike home folder: big media, installers, a duplicate video, look-alike photos,
/// stale downloads, caches and a game library.
fn write_home(root: &Path) -> std::io::Result<()> {
    let now = SystemTime::now();
    let sparse = |path: &str, bytes: u64, age_days: u64| -> std::io::Result<()> {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("demo files have parents"))?;
        let file = File::create(&path)?;
        file.set_len(bytes)?;
        file.set_modified(now - Duration::from_secs(age_days * DAY))
    };
    // Unique sizes keep analysis from hashing gigabytes of zeros; the copy pair matches.
    sparse("Movies/Japan 2025/Kyoto day 1.mov", 1_800 * MB, 240)?;
    sparse("Movies/Japan 2025/Kyoto day 1 copy.mov", 1_800 * MB, 30)?;
    sparse(
        "Movies/Japan 2025/Osaka night walk.mov",
        3 * GB + 211 * MB,
        236,
    )?;
    sparse("Movies/Japan 2025/Nara deer.mp4", 917 * MB, 238)?;
    sparse(
        "Movies/Screen Recordings/Demo take 3.mov",
        2 * GB + 405 * MB,
        60,
    )?;
    sparse(
        "Movies/Screen Recordings/Demo take 4.mov",
        2 * GB + 618 * MB,
        59,
    )?;
    sparse("Downloads/Xcode_16.4.xip", 4 * GB + 72 * MB, 400)?;
    sparse(
        "Downloads/ubuntu-24.04-desktop-arm64.iso",
        2 * GB + 984 * MB,
        210,
    )?;
    sparse("Downloads/Season 2 Episode 4.mkv.crdownload", 712 * MB, 120)?;
    sparse("Downloads/Old installers/Figma-124.dmg", 263 * MB, 520)?;
    sparse("Downloads/Old installers/Zoom-6.2.pkg", 142 * MB, 480)?;
    sparse("Downloads/Old installers/Blender-4.1.dmg", 371 * MB, 450)?;
    sparse("Downloads/Photos backup 2023.zip", 6 * GB + 337 * MB, 700)?;
    sparse("Music/Logic/Album demos.logicx", GB + 523 * MB, 90)?;
    sparse("Music/Samples/Drum kit.wav", 388 * MB, 300)?;
    sparse(
        "Games/Steam/steamapps/common/Hollow Peaks/data.pak",
        7 * GB + 504 * MB,
        45,
    )?;
    sparse(
        "Games/Steam/steamapps/common/Hollow Peaks/movies.pak",
        4 * GB + 9 * MB,
        45,
    )?;
    sparse("Documents/Thesis/Thesis final.pdf", 48 * MB, 400)?;
    sparse("Documents/Thesis/Thesis final (2).pdf", 49 * MB, 395)?;
    sparse("Documents/Taxes 2025.xlsx", 2 * MB + 117_000, 100)?;
    sparse("Documents/Design/Brand kit.fig", 611 * MB, 20)?;
    sparse(".npm/_cacache/content-v2/sha512/8f/demo", GB + 266 * MB, 15)?;
    sparse(
        "Library/Caches/Google/Chrome/Default/Cache/Cache_Data/data_1",
        904 * MB,
        2,
    )?;
    sparse("Code/storefront/node_modules/.bin/vite", 2 * MB, 30)?;
    sparse("Code/storefront/src/main.ts", 4_000, 3)?;
    fs::create_dir_all(root.join("Documents/Old drafts"))?;
    File::create(root.join("Downloads/untitled.txt"))?;

    // Holiday photos; the edited copy is a resized look-alike of its original.
    for (name, width, sun, shade) in [
        ("Pictures/Iceland/IMG_2041.jpg", 1600, 0.30, 0),
        ("Pictures/Iceland/IMG_2041 edited.jpg", 1200, 0.30, 6),
        ("Pictures/Iceland/IMG_2058.jpg", 1600, 0.72, 40),
        ("Pictures/Iceland/IMG_2063.jpg", 1600, 0.55, 90),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().expect("pictures folder"))?;
        photo(width, sun, shade)
            .save(&path)
            .map_err(std::io::Error::other)?;
    }
    Demo::new(root).populate()?;
    Ok(())
}

/// A simple sunset: sky gradient, sun and two mountain ridges.
fn photo(width: u32, sun: f32, shade: u8) -> image::RgbImage {
    let height = width * 2 / 3;
    let (w, h) = (width as f32, height as f32);
    image::RgbImage::from_fn(width, height, |x, y| {
        let (fx, fy) = (x as f32 / w, y as f32 / h);
        let ridge = 0.62 + 0.08 * (fx * 7.0).sin() + 0.04 * (fx * 17.0).cos();
        let near = 0.80 + 0.05 * (fx * 4.0 + 1.0).sin();
        if fy > near {
            return image::Rgb([24, 30, 52]);
        }
        if fy > ridge {
            return image::Rgb([58, 52, 92]);
        }
        let distance = ((fx - sun).powi(2) + (fy - 0.52).powi(2)).sqrt();
        if distance < 0.07 {
            return image::Rgb([255, 236, 180]);
        }
        let glow = (1.0 - distance).max(0.0);
        let red = 120.0 + 135.0 * fy + 40.0 * glow;
        let green = 70.0 + 110.0 * fy * glow;
        let blue = 170.0 - 90.0 * fy + f32::from(shade) * 0.5;
        image::Rgb([
            red.min(255.0) as u8,
            green.min(255.0) as u8,
            blue.min(255.0) as u8,
        ])
    })
}

/// Thousands of files in deep, varied folders, so the treemap fills with nested boxes of
/// every type: a camera roll by year and month, a music library, home videos, code projects,
/// client documents and app caches. Every size is distinct (its last four digits count up),
/// so duplicate analysis never hashes gigabytes of zeros.
struct Demo<'a> {
    root: &'a Path,
    now: SystemTime,
    seed: u64,
    count: u64,
}

impl<'a> Demo<'a> {
    fn new(root: &'a Path) -> Self {
        Self {
            root,
            now: SystemTime::now(),
            seed: 0x5eed_cafe,
            count: 0,
        }
    }

    /// A pseudo-random number below `below`, the same on every run.
    fn roll(&mut self, below: u64) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.seed >> 33) % below.max(1)
    }

    fn file(&mut self, path: PathBuf, low: u64, high: u64, age_days: u64) -> std::io::Result<()> {
        self.count += 1;
        let bytes = (low + self.roll(high - low)) / 10_000 * 10_000 + self.count;
        fs::create_dir_all(path.parent().expect("demo files have parents"))?;
        let file = File::create(self.root.join(path))?;
        file.set_len(bytes)?;
        file.set_modified(self.now - Duration::from_secs(age_days * DAY))
    }

    fn populate(&mut self) -> std::io::Result<()> {
        const MONTHS: [&str; 12] = [
            "01 January",
            "02 February",
            "03 March",
            "04 April",
            "05 May",
            "06 June",
            "07 July",
            "08 August",
            "09 September",
            "10 October",
            "11 November",
            "12 December",
        ];
        let root = self.root.to_path_buf();
        for year in 2019..=2025_u64 {
            for (month, name) in MONTHS.iter().enumerate() {
                let folder = root.join(format!("Pictures/Camera Roll/{year}/{name}"));
                let age = (2026 - year) * 365 + (11 - month as u64) * 30;
                for photo in 0..6 + self.roll(26) {
                    let name = format!("IMG_{:04}.HEIC", 1000 + photo * 7 + month as u64);
                    self.file(folder.join(name), 900_000, 4_800_000, age)?;
                }
                if self.roll(3) == 0 {
                    self.file(folder.join("Live clip.MOV"), 20 * MB, 140 * MB, age)?;
                }
            }
        }
        for edit in 0..18 {
            self.file(
                root.join(format!("Pictures/Edits/Retouch {edit:02}.psd")),
                60 * MB,
                420 * MB,
                90 + edit * 9,
            )?;
        }

        const ARTISTS: [&str; 12] = [
            "Aurora Lane",
            "The Tidewaters",
            "Kenji Mori",
            "Velvet Static",
            "Lumen",
            "Night Market",
            "Sora Quartet",
            "Paper Moons",
            "Delta Bloom",
            "Orchid Avenue",
            "Glass Harbor",
            "Hikari",
        ];
        for (index, artist) in ARTISTS.iter().enumerate() {
            for album in 0..1 + self.roll(3) {
                let folder = root.join(format!("Music/Library/{artist}/Album {}", album + 1));
                for track in 1..=8 + self.roll(7) {
                    self.file(
                        folder.join(format!("{track:02} Track.flac")),
                        14 * MB,
                        46 * MB,
                        200 + index as u64 * 40,
                    )?;
                }
                self.file(folder.join("cover.jpg.icloud"), 400_000, 900_000, 200)?;
            }
        }
        for podcast in 0..24 {
            self.file(
                root.join(format!("Music/Podcasts/Episode {podcast:03}.mp3")),
                30 * MB,
                90 * MB,
                10 + podcast * 7,
            )?;
        }

        for year in 2021..=2025_u64 {
            for clip in 0..3 + self.roll(4) {
                self.file(
                    root.join(format!(
                        "Movies/Home Videos/{year}/VID_{year}_{clip:02}.mp4"
                    )),
                    90 * MB,
                    420 * MB,
                    (2026 - year) * 365,
                )?;
            }
        }

        const REPOS: [(&str, &str); 9] = [
            ("storefront", "ts"),
            ("weather-api", "rs"),
            ("ml-notebooks", "py"),
            ("mobile-app", "swift"),
            ("portfolio", "tsx"),
            ("data-pipeline", "py"),
            ("game-jam-2024", "cs"),
            ("dotfiles", "sh"),
            ("photo-sorter", "go"),
        ];
        const MODULES: [&str; 8] = [
            "api", "ui", "core", "auth", "store", "utils", "jobs", "tests",
        ];
        for (index, (repo, extension)) in REPOS.iter().enumerate() {
            let folder = root.join(format!("Code/{repo}"));
            for module in MODULES.iter().take(3 + self.roll(6) as usize) {
                for source in 0..4 + self.roll(18) {
                    self.file(
                        folder.join(format!("src/{module}/{module}_{source:02}.{extension}")),
                        2_000,
                        60_000,
                        3 + index as u64 * 11,
                    )?;
                }
            }
            for asset in 0..self.roll(24) {
                self.file(
                    folder.join(format!("assets/icon-{asset:02}.svg")),
                    2_000,
                    40_000,
                    30,
                )?;
            }
            if self.roll(2) == 0 {
                for part in 0..2 + self.roll(5) {
                    self.file(
                        folder.join(format!("data/part-{part:03}.parquet")),
                        40 * MB,
                        600 * MB,
                        60,
                    )?;
                }
            }
            self.file(folder.join("README.md"), 2_000, 12_000, 5)?;
        }

        const CLIENTS: [&str; 6] = [
            "Northwind",
            "Bluebird Studio",
            "Acme Labs",
            "Harbor & Co",
            "Kinfolk",
            "Mosaic",
        ];
        const KINDS: [(&str, u64, u64); 5] = [
            ("pdf", 200_000, 40 * MB),
            ("docx", 60_000, 8 * MB),
            ("xlsx", 40_000, 6 * MB),
            ("pptx", 2 * MB, 90 * MB),
            ("key", 4 * MB, 120 * MB),
        ];
        for (index, client) in CLIENTS.iter().enumerate() {
            for year in 2023..=2025_u64 {
                for doc in 0..6 + self.roll(14) {
                    let (extension, low, high) = KINDS[self.roll(5) as usize];
                    let path =
                        format!("Documents/Clients/{client}/{year}/Brief {doc:02}.{extension}");
                    self.file(
                        root.join(path),
                        low,
                        high,
                        (2026 - year) * 365 + index as u64,
                    )?;
                }
            }
        }

        const APPS: [&str; 8] = [
            "Spotify", "Slack", "Figma", "Zoom", "Discord", "VS Code", "Notion", "Arc",
        ];
        for app in APPS {
            for entry in 0..8 + self.roll(30) {
                let age = 1 + self.roll(20);
                self.file(
                    root.join(format!("Library/Caches/{app}/cache-{entry:03}.bin")),
                    300_000,
                    28 * MB,
                    age,
                )?;
            }
        }
        Ok(())
    }
}
