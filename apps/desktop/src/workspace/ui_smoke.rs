//! Off-screen UI smoke run: scans a synthetic folder, opens every tab,
//! checks Space Map, and saves screenshots for review. It renders into a Metal texture,
//! so it needs no screen recording permission.
//!
//! Built only with the `ui-smoke` feature and started by `tests/ui_smoke.rs`, because the
//! macOS platform must be created on the main thread, which libtest does not provide.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::{AnyWindowHandle, AppContext as _, VisualTestAppContext, WindowHandle, px, size};

use super::clinical::Tab;
use super::{Page, Workspace};

mod showcase;

const TABS: [(Tab, &str); 3] = [
    (Tab::Space, "space"),
    (Tab::CleanUp, "clean-up"),
    (Tab::History, "history"),
];

/// Runs the smoke check and writes `<tab>.png` files into `shots`.
/// Refuses to run unless `STORAGE_CLINIC_DATA_DIR` points away from the real app data.
pub(crate) fn run(shots: &Path) -> Result<(), Box<dyn Error>> {
    if std::env::var_os("STORAGE_CLINIC_DATA_DIR").is_none_or(|data| data.is_empty()) {
        return Err(
            "set STORAGE_CLINIC_DATA_DIR so the smoke run cannot touch real app data".into(),
        );
    }
    if let Some(home) = std::env::var_os("STORAGE_CLINIC_SHOWCASE") {
        return showcase::run(Path::new(&home), &shots.join("showcase"));
    }
    let fixture = tempfile::tempdir()?;
    // Cleanup refuses linked ancestors, and macOS temp folders sit under the /var link.
    let root = fixture.path().canonicalize()?.join("you");
    write_fixture(&root)?;
    fs::create_dir_all(shots)?;

    let platform = gpui_kit::platform::current_platform(false);
    let mut cx =
        VisualTestAppContext::with_asset_source(platform, Arc::new(crate::assets::AppAssets));
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::assets::load_fonts(cx);
    });
    let window: WindowHandle<Workspace> = cx
        .open_offscreen_window(size(px(1280.0), px(820.0)), |window, cx| {
            cx.new(|cx| Workspace::new(window, cx))
        })?;
    settle(&mut cx);

    // A fresh data folder opens on the terms; nothing else works until they are accepted.
    capture(&mut cx, window.into(), &shots.join("first-run-terms.png"))?;
    window.update(&mut cx, |workspace, _, cx| workspace.accept_terms(cx))?;
    ensure(
        crate::workspace::preferences::Preferences::load().terms_accepted
            == crate::workspace::terms::TERMS_VERSION,
        "accepting the terms is saved",
    )?;
    settle(&mut cx);
    // Before any scan the tabs show the drop area.
    capture(&mut cx, window.into(), &shots.join("start.png"))?;

    window.update(&mut cx, |workspace, _, cx| {
        workspace.scan_again(root.clone(), cx)
    })?;
    cx.run_until_parked();
    // While it indexes, the content shows the loading screen.
    if window.update(&mut cx, |workspace, _, _| workspace.scan.active.is_some())? {
        capture(&mut cx, window.into(), &shots.join("scanning.png"))?;
    }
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
    ensure(finished, "the scan and its analysis finished")?;
    let (scan_id, error, duplicates, skipped) = window.update(&mut cx, |workspace, _, _| {
        (
            workspace.results.saved_scan().map(|scan| scan.id),
            workspace.scan.error.clone(),
            workspace
                .results
                .saved_scan()
                .map(|scan| scan.duplicate_group_count),
            workspace
                .scan
                .report
                .as_ref()
                .map(|report| report.scoped_out_count),
        )
    })?;
    ensure(
        duplicates == Some(1),
        &format!("analysis found the copied movie: {duplicates:?}"),
    )?;
    ensure(
        skipped == Some(2),
        &format!("smart scope skipped node_modules and .git: {skipped:?}"),
    )?;
    settle(&mut cx);
    let caches = window.update(&mut cx, |workspace, _, _| {
        workspace
            .overview
            .data
            .as_ref()
            .map(|data| data.caches.len())
    })?;
    ensure(
        caches == Some(1),
        &format!("Overview found the npm cache: {caches:?}"),
    )?;
    ensure(error.is_none(), &format!("the scan succeeded: {error:?}"))?;
    ensure(scan_id.is_some(), "the scan was saved")?;

    // Analysis that finds groups raises a toast whose button opens Review.
    let toast = window.update(&mut cx, |workspace, _, _| {
        workspace
            .toast
            .as_ref()
            .map(|toast| (toast.message.clone(), toast.action.map(|(_, page)| page)))
    })?;
    ensure(
        matches!(&toast, Some((message, Some(Page::Review))) if message.contains("duplicate group")),
        &format!("finished analysis raised a Review toast: {toast:?}"),
    )?;
    capture(&mut cx, window.into(), &shots.join("analysis-toast.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.toast = None;
        cx.notify();
    })?;

    for (tab, name) in TABS {
        window.update(&mut cx, |workspace, _, cx| workspace.open_tab(tab, cx))?;
        settle(&mut cx);
        capture(&mut cx, window.into(), &shots.join(format!("{name}.png")))?;
        if tab == Tab::Space {
            // Wheel down over the page: the map, table and details must stay reachable.
            cx.simulate_event(
                window.into(),
                gpui::ScrollEvent {
                    position: gpui::point(px(420.0), px(560.0)),
                    delta: gpui::ScrollDelta::Lines(gpui::point(0.0, -40.0)),
                    ..Default::default()
                },
            );
            settle(&mut cx);
            capture(
                &mut cx,
                window.into(),
                &shots.join(format!("{name}-scrolled.png")),
            )?;
        }
    }
    for (open, name) in [(true, "settings"), (false, "how-it-works")] {
        window.update(&mut cx, |workspace, _, cx| {
            workspace.settings_open = open;
            workspace.info_open = !open;
            cx.notify();
        })?;
        settle(&mut cx);
        capture(&mut cx, window.into(), &shots.join(format!("{name}.png")))?;
    }

    // The AI remote: point at a file with a note, queue a suggestion, refuse a move without
    // the user's words.
    use clinical_remote::{Command, QueueItem};
    let target = window.update(&mut cx, |workspace, _, _| {
        workspace
            .results
            .saved_scan()
            .map(|scan| scan.root.join("Downloads").join("Tool.dmg"))
    })?;
    let target = target.ok_or("an open scan")?;
    let shown = window.update(&mut cx, |workspace, window, cx| {
        workspace.handle_remote(
            Command::ShowPath {
                path: target.clone(),
                note: Some("An installer you no longer need once the app is installed.".into()),
            },
            window,
            cx,
        )
    })?;
    ensure(shown.ok, &format!("show_path: {}", shown.message))?;
    for _ in 0..5 {
        settle(&mut cx);
    }
    capture(&mut cx, window.into(), &shots.join("claude-show.png"))?;
    let queued = window.update(&mut cx, |workspace, window, cx| {
        workspace.handle_remote(
            Command::QueueItems {
                items: vec![QueueItem {
                    path: target.clone(),
                    keeper: None,
                }],
                reason: "Installer already used".into(),
            },
            window,
            cx,
        )
    })?;
    ensure(queued.ok, &format!("queue: {}", queued.message))?;
    for _ in 0..20 {
        settle(&mut cx);
    }
    let status = window.update(&mut cx, |workspace, window, cx| {
        workspace.handle_remote(Command::Status, window, cx)
    })?;
    let note = status
        .data
        .as_ref()
        .and_then(|data| data["queue"].as_array())
        .and_then(|queue| {
            queue
                .iter()
                .find(|item| item["path"] == serde_json::json!(target))
                .map(|item| item["claude_note"].clone())
        });
    ensure(
        note == Some(serde_json::json!("Installer already used")),
        &format!("the suggestion is queued with its note: {:?}", status.data),
    )?;
    capture(&mut cx, window.into(), &shots.join("claude-queue.png"))?;
    // A copy with exact duplicates is never queued without the copy that stays.
    let copy = window.update(&mut cx, |workspace, _, _| {
        workspace
            .results
            .saved_scan()
            .map(|scan| scan.root.join("Movies").join("trip.mov"))
    })?;
    let copy = copy.ok_or("an open scan")?;
    window.update(&mut cx, |workspace, window, cx| {
        workspace.handle_remote(
            Command::QueueItems {
                items: vec![QueueItem {
                    path: copy.clone(),
                    keeper: None,
                }],
                reason: "Duplicate".into(),
            },
            window,
            cx,
        )
    })?;
    for _ in 0..20 {
        settle(&mut cx);
    }
    let (queued_copy, status) = window.update(&mut cx, |workspace, _, _| {
        (
            workspace.cleanup.queued_id(&copy).is_some(),
            workspace.cleanup.status_text(),
        )
    })?;
    ensure(
        !queued_copy
            && status
                .as_deref()
                .is_some_and(|status| status.contains("keeper")),
        &format!("a duplicate without a keeper is refused, status {status:?}"),
    )?;
    let refused = window.update(&mut cx, |workspace, window, cx| {
        workspace.handle_remote(
            Command::MoveQueuedToTrash {
                approval: " ".into(),
            },
            window,
            cx,
        )
    })?;
    ensure(!refused.ok, "moving without the user's words is refused")?;
    // Back to the scan root for the steps that follow.
    window.update(&mut cx, |workspace, _, cx| {
        workspace.ai_tour = None;
        if let Some(root) = workspace.results.saved_scan().map(|scan| scan.root.clone()) {
            workspace.space_map.reveal(&root, cx);
        }
    })?;
    for _ in 0..5 {
        settle(&mut cx);
    }
    window.update(&mut cx, |workspace, _, cx| {
        workspace.settings_open = false;
        workspace.info_open = false;
        cx.notify();
    })?;

    // A button that opens a page lands on the tab that shows it.
    let routed = window.update(&mut cx, |workspace, _, _| {
        workspace.show_page(Page::Review);
        let review = workspace.tab;
        workspace.show_page(Page::Recovery);
        (review, workspace.tab)
    })?;
    ensure(
        routed == (Tab::CleanUp, Tab::History),
        "Review opens Clean up and Recovery opens History",
    )?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.show_page(Page::SpaceMap);
        workspace.load_page(Page::SpaceMap, cx);
    })?;
    settle(&mut cx);

    // Space Map totals the scan, lists the largest folder first and opens it on request.
    let (map_scan, first, folder) = window.update(&mut cx, |workspace, _, cx| {
        let map = &mut workspace.space_map;
        let map_scan = map.scan_id();
        let Some(summary) = &map.summary else {
            return (map_scan, None, None);
        };
        let first = summary.entries.first().map(|entry| entry.name.clone());
        if let Some(movies) = summary
            .entries
            .iter()
            .position(|entry| entry.name == "Movies")
        {
            map.choose(movies, cx);
        }
        (map_scan, first, Some(map.folder.clone()))
    })?;
    ensure(map_scan == scan_id, "Space Map shows the saved scan")?;
    ensure(
        first.as_deref() == Some("Movies".as_ref()),
        &format!("Movies is the largest entry, found {first:?}"),
    )?;
    ensure(
        folder == Some(root.join("Movies")),
        "choosing Movies opens it",
    )?;
    settle(&mut cx);
    let opened = window.update(&mut cx, |workspace, _, _| {
        let map = &workspace.space_map;
        map.summary.as_ref().map(|summary| summary.entries.len())
    })?;
    ensure(
        opened == Some(2),
        &format!("Movies holds two entries, found {opened:?}"),
    )?;
    capture(&mut cx, window.into(), &shots.join("movies.png"))?;

    // Searching from the scan root lights up the matching box deep inside Movies.
    window.update(&mut cx, |workspace, _, cx| {
        let map = &mut workspace.space_map;
        map.search_for("copy");
        if let Some(root) = map.folder.parent().map(Path::to_path_buf) {
            map.open_folder(root, cx);
        }
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("search.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.space_map.search_for("");
        cx.notify();
    })?;

    // Move to Trash previews a folder's contents first; the smoke run never confirms.
    window.update(&mut cx, |workspace, _, cx| {
        let scan = workspace.results.saved_scan().cloned();
        if let Some(scan) = scan {
            workspace.ask_trash(scan, root.join("Movies"), cx);
        }
    })?;
    settle(&mut cx);
    let preview = window.update(&mut cx, |workspace, _, _| workspace.trash_preview())?;
    ensure(
        preview == Ok(Some(2)),
        &format!("the Trash preview lists Movies' two files: {preview:?}"),
    )?;
    capture(&mut cx, window.into(), &shots.join("trash-preview.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.trash = None;
        cx.notify();
    })?;

    // A Files row's Details button opens the details dialog over Amber Deck.
    window.update(&mut cx, |workspace, _, cx| {
        workspace.show_page(Page::Results);
        workspace.load_page(Page::Results, cx);
    })?;
    settle(&mut cx);
    let shown = window.update(&mut cx, |workspace, _, cx| {
        workspace.file_action(super::results::RowAction::Inspect, 0, cx);
        workspace.results.detail_modal(cx).is_some()
    })?;
    ensure(shown, "the Details button opens the file details dialog")?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("file-details.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.file_action(super::results::RowAction::Trash, 0, cx);
    })?;
    settle(&mut cx);
    let trash = window.update(&mut cx, |workspace, _, cx| {
        (
            workspace.results.detail_modal(cx).is_some(),
            workspace.trash_preview(),
        )
    })?;
    ensure(
        !trash.0 && trash.1 == Ok(None),
        &format!("Move to Trash from Files previews a file: {trash:?}"),
    )?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.trash = None;
        cx.notify();
    })?;

    // Ticking a closed exact-duplicate group keeps its oldest copy and queues the other.
    window.update(&mut cx, |workspace, _, cx| {
        workspace.show_page(Page::Review);
        workspace.load_page(Page::Review, cx);
        workspace
            .review
            .show(super::review::ReviewKind::ExactDuplicates, cx);
    })?;
    settle(&mut cx);
    let group = window.update(&mut cx, |workspace, _, _| workspace.review.first_group_id())?;
    ensure(group.is_some(), "Clean up lists a duplicate group")?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.queue_duplicate_group(group.unwrap_or_default(), cx)
    })?;
    for _ in 0..20 {
        settle(&mut cx);
    }
    let queued = window.update(&mut cx, |workspace, _, _| workspace.cleanup.queued_count())?;
    ensure(
        queued >= 1,
        &format!("ticking the group queued its other copy, found {queued} queued"),
    )?;
    capture(&mut cx, window.into(), &shots.join("clean-up-queued.png"))?;

    // An empty folder queues from its checkbox the same way.
    window.update(&mut cx, |workspace, _, cx| {
        workspace
            .review
            .show(super::review::ReviewKind::EmptyFolders, cx);
    })?;
    settle(&mut cx);
    let before = window.update(&mut cx, |workspace, _, _| workspace.cleanup.queued_count())?;
    window.update(&mut cx, |workspace, _, cx| {
        if let (Some(scan), Some(folder)) = (
            workspace.results.saved_scan().cloned(),
            workspace.review.first_empty_folder(),
        ) {
            workspace.queue_cleanup(scan, vec![(folder, None)], cx);
        }
    })?;
    for _ in 0..20 {
        settle(&mut cx);
    }
    let (after, status) = window.update(&mut cx, |workspace, _, _| {
        (
            workspace.cleanup.queued_count(),
            workspace.cleanup.status_text(),
        )
    })?;
    ensure(
        after == before + 1,
        &format!("an empty folder queued: {before} -> {after}, status {status:?}"),
    )?;

    // Ticking a similar-image group keeps the largest image and queues the rest as picks.
    window.update(&mut cx, |workspace, _, cx| {
        workspace
            .review
            .show(super::review::ReviewKind::SimilarImages, cx);
    })?;
    settle(&mut cx);
    let group = window.update(&mut cx, |workspace, _, _| workspace.review.first_group_id())?;
    ensure(group.is_some(), "Clean up lists a similar-image group")?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.queue_duplicate_group(group.unwrap_or_default(), cx)
    })?;
    for _ in 0..20 {
        settle(&mut cx);
    }
    let (similar, status) = window.update(&mut cx, |workspace, _, _| {
        (
            workspace.cleanup.queued_count(),
            workspace.cleanup.status_text(),
        )
    })?;
    ensure(
        similar > after,
        &format!("a similar image queued: {after} -> {similar}, status {status:?}"),
    )?;
    capture(&mut cx, window.into(), &shots.join("clean-up-similar.png"))?;

    // Review's other findings.
    for (kind, name) in [
        (
            super::review::ReviewKind::CleanupCandidates,
            "review-candidates",
        ),
        (
            super::review::ReviewKind::EmptyFolders,
            "review-empty-folders",
        ),
    ] {
        window.update(&mut cx, |workspace, _, cx| {
            workspace.show_page(Page::Review);
            workspace.load_page(Page::Review, cx);
            workspace.review.show(kind, cx);
        })?;
        settle(&mut cx);
        capture(&mut cx, window.into(), &shots.join(format!("{name}.png")))?;
    }
    // Clean up's search narrows Clean up only; Space's search stays as it was.
    let mut found = Vec::new();
    for query in ["no-such-name", "trip"] {
        window.update(&mut cx, |workspace, _, cx| {
            workspace.show_page(Page::Review);
            workspace
                .review
                .show(super::review::ReviewKind::ExactDuplicates, cx);
            workspace.review.set_search(query, cx);
        })?;
        for _ in 0..5 {
            settle(&mut cx);
        }
        found.push(window.update(&mut cx, |workspace, _, cx| {
            (
                workspace.review.group_count(),
                workspace
                    .results
                    .search_input()
                    .read(cx)
                    .value()
                    .to_string(),
            )
        })?);
    }
    ensure(
        found == [(0, String::new()), (1, String::new())],
        &format!("Clean up search alone narrows its groups: {found:?}"),
    )?;
    capture(&mut cx, window.into(), &shots.join("clean-up-search.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.review.set_search("", cx)
    })?;

    // History by month, narrowed to one scanned folder, with the folder menu open.
    window.update(&mut cx, |workspace, _, cx| {
        workspace.show_page(Page::History);
        workspace.load_page(Page::History, cx);
    })?;
    settle(&mut cx);
    window.update(&mut cx, |workspace, _, cx| {
        let root = workspace
            .history
            .scans()
            .first()
            .map(|scan| scan.root.clone());
        workspace.history.folder = root;
        workspace.history.menu = Some(super::history::FilterMenu::Folder);
        cx.notify();
    })?;
    settle(&mut cx);
    capture(&mut cx, window.into(), &shots.join("history-filtered.png"))?;
    window.update(&mut cx, |workspace, _, cx| {
        workspace.history.folder = None;
        workspace.history.menu = None;
        cx.notify();
    })?;

    // Scrolled down the files table, the back-to-top button shows.
    window.update(&mut cx, |workspace, _, cx| {
        workspace.open_tab(Tab::Space, cx);
        workspace.results.scroll_files_to(60);
        cx.notify();
    })?;
    for _ in 0..3 {
        settle(&mut cx);
    }
    capture(&mut cx, window.into(), &shots.join("files-scrolled.png"))?;

    // With every column shown the table is wider than the window: its scrollbar stays in
    // view, and a sideways wheel (what Shift+wheel sends on Windows) moves the columns.
    window.update(&mut cx, |workspace, _, cx| {
        workspace.results.scroll_files_to(0);
        workspace
            .results
            .page
            .set_offset(gpui::point(px(0.0), px(0.0)));
        workspace
            .results
            .set_columns(&super::results::FileColumn::ALL, cx);
        cx.notify();
    })?;
    for _ in 0..3 {
        settle(&mut cx);
    }
    let before = window.update(&mut cx, |workspace, _, _| {
        workspace.results.sideways.offset().x
    })?;
    capture(&mut cx, window.into(), &shots.join("files-columns.png"))?;
    // Scroll the page to its end so the rows fill the window above the bottom dock, then
    // point at them.
    window.update(&mut cx, |workspace, _, cx| {
        let page = &workspace.results.page;
        page.set_offset(gpui::point(px(0.0), -page.max_offset().y));
        cx.notify();
    })?;
    settle(&mut cx);
    let over_rows = gpui::point(px(400.0), px(420.0));
    cx.simulate_event(
        window.into(),
        gpui::MouseMoveEvent {
            position: over_rows,
            ..Default::default()
        },
    );
    cx.simulate_event(
        window.into(),
        gpui::ScrollEvent {
            position: over_rows,
            delta: gpui::ScrollDelta::Lines(gpui::point(-20.0, 0.0)),
            ..Default::default()
        },
    );
    settle(&mut cx);
    let (after, max) = window.update(&mut cx, |workspace, _, _| {
        let handle = &workspace.results.sideways;
        (handle.offset().x, handle.max_offset().x)
    })?;
    capture(&mut cx, window.into(), &shots.join("files-sideways.png"))?;
    ensure(
        after < before,
        &format!(
            "a sideways wheel scrolls the table's columns: {before:?} -> {after:?}, max {max:?}"
        ),
    )?;

    // Clear all empties the queue in one step, and nothing moves.
    window.update(&mut cx, |workspace, _, cx| {
        let ids = workspace
            .cleanup
            .queued()
            .iter()
            .map(|item| item.id)
            .collect();
        workspace.remove_cleanup(ids, cx);
    })?;
    for _ in 0..20 {
        settle(&mut cx);
    }
    let left = window.update(&mut cx, |workspace, _, _| workspace.cleanup.queued_count())?;
    ensure(
        left == 0,
        &format!("Clear all empties the queue: {left} left"),
    )?;
    Ok(())
}

fn ensure(condition: bool, what: &str) -> Result<(), Box<dyn Error>> {
    if condition {
        Ok(())
    } else {
        Err(format!("UI smoke check failed: {what}").into())
    }
}

/// Lets background loads finish and scan progress polling run.
fn settle(cx: &mut VisualTestAppContext) {
    for _ in 0..5 {
        cx.run_until_parked();
        cx.advance_clock(Duration::from_millis(100));
    }
    cx.run_until_parked();
}

fn capture(
    cx: &mut VisualTestAppContext,
    window: AnyWindowHandle,
    file: &Path,
) -> Result<(), Box<dyn Error>> {
    let image = cx.capture_screenshot(window)?;
    let distinct: std::collections::HashSet<_> = image.pixels().step_by(97).copied().collect();
    ensure(
        distinct.len() > 8,
        &format!("{} rendered more than a blank fill", file.display()),
    )?;
    image.save(file)?;
    Ok(())
}

/// A small synthetic home folder with duplicates, similar images and cleanup candidates.
fn write_fixture(root: &Path) -> std::io::Result<()> {
    let file = |path: &str, bytes: Vec<u8>| -> std::io::Result<PathBuf> {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("fixture files have parents"))?;
        fs::write(&path, bytes)?;
        Ok(path)
    };
    file("Movies/trip.mov", vec![7; 900_000])?;
    file("Movies/Old/trip copy.mov", vec![7; 900_000])?;
    file("Downloads/Tool.dmg", vec![3; 400_000])?;
    file("Downloads/movie.mp4.crdownload", vec![4; 120_000])?;
    file("Documents/notes.txt", b"synthetic notes".to_vec())?;
    file("Documents/empty.txt", Vec::new())?;
    fs::create_dir_all(root.join("Documents/Old drafts"))?;
    file(".DS_Store", vec![0; 6])?;
    file("Code/app/package.json", b"{}".to_vec())?;
    file("Code/app/node_modules/left-pad/index.js", vec![1; 300_000])?;
    file("Code/app/.git/HEAD", b"ref: refs/heads/main".to_vec())?;
    file(".npm/_cacache/content-v2/sha512/aa/bb", vec![2; 50_000])?;
    for (name, shade) in [("sunrise.png", 0u8), ("sunrise-copy.png", 2)] {
        let image = image::RgbImage::from_fn(64, 48, |x, _| {
            let value = (x as u8).saturating_mul(4).saturating_add(shade);
            image::Rgb([value, value / 2, 200])
        });
        let path = root.join("Pictures").join(name);
        fs::create_dir_all(path.parent().expect("pictures folder"))?;
        image.save(&path).map_err(std::io::Error::other)?;
    }
    // A long Space Map list at the root, to check every view still scrolls to its controls.
    for index in 0..120 {
        file(
            &format!("note-{index:03}.txt"),
            format!("note {index}").into_bytes(),
        )?;
    }
    Ok(())
}
