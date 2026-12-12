//! README screenshots: scans a lifelike demo home folder and saves the main views.
//! Run with `STORAGE_CLINIC_SHOWCASE=<new folder>` beside the usual smoke variables, for
//! example `/Users/Shared/maya`, so paths in the shots look like a real home folder.
//! Large files are sparse, so the demo takes almost no disk space.

use std::error::Error;
use std::fs::{self, File};
use std::path::Path;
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
        23 * GB + 504 * MB,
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
