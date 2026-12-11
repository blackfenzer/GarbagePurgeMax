//! The Space tab, after `docs/design/clinical.html`: the capacity header, the Space Map
//! card and the Files card on the left, and the details panel on the right. The page
//! scrolls as a whole when the window is short.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, StyledImage as _, div, img,
    px, relative,
};

use super::Workspace;
use super::open_file::{self, Tint};
use super::results::{RowAction, error_text, summary_line};
use super::scan::format_bytes;
use super::space_map::fraction;
use super::theme::type_color;
use super::ui::{self, Variant, color};

/// The capacity bar's colours for the scan root's largest entries, in order.
const CAPACITY_COLORS: [u32; 7] = [
    0x7c8cff, 0xf472b6, 0xfb923c, 0x34d399, 0x60a5fa, 0xa78bfa, 0xfacc15,
];
/// The pinned details panel's width.
const DETAILS_WIDTH: f32 = 340.;
/// The details panel's preview for a folder.
const FOLDER_PREVIEW: u32 = 0xeef0ff;

pub(super) fn render(workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let has_scan = workspace.results.is_saved() || workspace.scan.report.is_some();
    let mut left = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .pt(px(16.))
        .pl(px(20.))
        .pr(px(4.))
        .pb(px(24.))
        .children(activity(workspace, cx))
        .children(capacity_header(workspace))
        .children(workspace.scan.error.clone().map(error_text))
        .child(workspace.space_map.card(cx));
    if has_scan {
        left = left.child(
            workspace
                .results
                .files_card(workspace.space_map.folder_name(), cx),
        );
    }
    // The details panel is pinned beside the scrolling column, so it stays in view at the
    // bottom of a long table.
    div()
        .flex()
        .size_full()
        .child(
            div()
                .id("space-tab")
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .overflow_y_scroll()
                .child(left),
        )
        .children(has_scan.then(|| {
            div()
                .id("space-details")
                .flex_none()
                .w(px(DETAILS_WIDTH))
                .h_full()
                .overflow_y_scroll()
                .pt(px(16.))
                .pl(px(12.))
                .pr(px(20.))
                .pb(px(24.))
                .child(details(workspace, cx))
        }))
        .into_any_element()
}

/// A one-line status while a scan or its analysis runs, with Cancel for the analysis
/// (the top bar cancels scans).
fn activity(workspace: &Workspace, cx: &Context<Workspace>) -> Option<Div> {
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .text_size(px(13.))
        .text_color(color(ui::MUTED));
    if let Some(active) = &workspace.scan.active {
        let progress = active.progress;
        return Some(line.child(format!(
            "{} {} · {} files · {}",
            if active.analyzing {
                "Checking"
            } else {
                "Scanning"
            },
            active.root.display(),
            progress.files,
            format_bytes(progress.logical_bytes)
        )));
    }
    let analysis = workspace.scan.analysis.as_ref()?;
    let progress = &analysis.progress;
    let status = if progress.comparing_images.load(Ordering::Relaxed) {
        format!(
            "Comparing images {} / {}",
            progress.images_done.load(Ordering::Relaxed),
            progress.images_total.load(Ordering::Relaxed)
        )
    } else {
        format!(
            "Checking duplicates {} / {}",
            progress.candidates_checked.load(Ordering::Relaxed),
            progress.candidates_total.load(Ordering::Relaxed)
        )
    };
    let cancel = ui::button(
        "cancel-analysis",
        if analysis.cancelling {
            "Cancelling…"
        } else {
            "Cancel"
        },
        Variant::Quiet,
        !analysis.cancelling,
        true,
    )
    .when(!analysis.cancelling, |button| {
        button.on_click(cx.listener(|workspace, _, _, cx| workspace.cancel_analysis(cx)))
    });
    Some(
        line.child(status)
            .child(ui::info_hint(
                "analysis-facts",
                format!(
                    "{} · {} image workers. Results stay browsable while this runs.",
                    analysis.root.display(),
                    analysis.workers
                ),
            ))
            .child(cancel),
    )
}

/// The scan root's name, its volume's used and total space, and a bar of the root's
/// largest entries. Without the volume's numbers it shows the scan's own size.
fn capacity_header(workspace: &Workspace) -> Option<Div> {
    let scan = workspace.results.saved_scan()?;
    let map = &workspace.space_map;
    let (figure, of, whole) = match map.disk() {
        Some(disk) if disk.capacity_bytes > 0 => (
            format_bytes(disk.capacity_bytes.saturating_sub(disk.available_bytes)),
            format!("used of {}", format_bytes(disk.capacity_bytes)),
            disk.capacity_bytes,
        ),
        _ => (
            format_bytes(scan.progress.logical_bytes),
            "scanned".to_string(),
            scan.progress.logical_bytes,
        ),
    };
    let root_name = scan.root.file_name().map_or_else(
        || scan.root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let facts = summary_line(scan.progress, scan.cancelled, scan.large_file_count);
    let mut bar = div()
        .flex()
        .flex_1()
        .flex_basis(px(320.))
        .gap(px(2.))
        .h(px(8.))
        .mb(px(10.))
        .rounded_full()
        .overflow_hidden()
        .bg(color(ui::ROW_LINE));
    for (position, ((name, bytes), hex)) in
        map.root_entries().iter().zip(CAPACITY_COLORS).enumerate()
    {
        let share = fraction(*bytes, whole);
        if share <= 0.0 {
            continue;
        }
        bar = bar.child(ui::with_tooltip(
            div()
                .id(("capacity", position))
                .h_full()
                .w(relative(share))
                // A tiny scan on a big disk still shows where its space went.
                .min_w(px(3.))
                .when(position == 0, |segment| segment.rounded_l_full())
                .bg(color(hex)),
            format!("{name} · {}", format_bytes(*bytes)),
        ));
    }
    let header = div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap_x(px(24.))
        .gap_y(px(12.))
        .child(
            div()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_xs()
                        .text_color(color(ui::MUTED))
                        .child(root_name)
                        .child(ui::info_hint("scan-facts", facts)),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(28.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(figure),
                        )
                        .child(div().text_color(color(ui::MUTED)).child(of)),
                ),
        )
        .child(bar);
    let first_error = scan.first_error.clone().map(|error| {
        error_text(format!(
            "{} could not be read. First: {error}",
            super::scan::count(scan.progress.errors, "item")
        ))
        .text_xs()
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(header)
            .children(first_error),
    )
}

/// What the details panel shows.
struct Details {
    name: String,
    path: PathBuf,
    is_folder: bool,
    /// The preview's pastel background.
    preview: Hsla,
    stats: [(&'static str, String); 3],
    /// The Files row, for a file picked in the table.
    row: Option<usize>,
    /// Whether Move to Trash is offered; never for the scan root.
    movable: bool,
}

/// The details panel: the file picked in the table, else the box picked in the treemap,
/// else the open folder.
fn details(workspace: &Workspace, cx: &Context<Workspace>) -> Div {
    let panel = div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(14.))
        .p(px(16.))
        .rounded(px(ui::CARD_RADIUS))
        .border_1()
        .border_color(color(ui::BORDER))
        .bg(color(ui::WHITE));
    let Some(scan) = workspace.results.saved_scan() else {
        return panel.child(
            div()
                .text_size(px(13.))
                .text_color(color(ui::MUTED))
                .child("Pick a file or folder to see its details."),
        );
    };
    let of_scan = |bytes: u64| {
        ("Of scan", {
            // Whole percents from 10 up keep the figure inside its cell.
            let percent = fraction(bytes, scan.progress.logical_bytes) * 100.0;
            if percent >= 10.0 {
                format!("{percent:.0}%")
            } else {
                format!("{percent:.1}%")
            }
        })
    };
    let details = if let Some((index, _, file)) = workspace.results.selected_file() {
        let kind = scan_engine::file_type(&file.path);
        Details {
            name: display_name(&file.path),
            path: file.path.clone(),
            is_folder: false,
            preview: Hsla {
                a: 0.35,
                ..type_color(kind)
            },
            stats: [
                ("Size", format_bytes(file.logical_bytes)),
                ("Kind", kind.to_string()),
                of_scan(file.logical_bytes),
            ],
            row: Some(index),
            movable: true,
        }
    } else if let Some(focus) = workspace.space_map.focus() {
        Details {
            name: focus.name,
            preview: if focus.is_folder {
                color(FOLDER_PREVIEW)
            } else {
                Hsla {
                    a: 0.35,
                    ..type_color(scan_engine::file_type(&focus.path))
                }
            },
            path: focus.path,
            is_folder: focus.is_folder,
            stats: [
                ("Size", format_bytes(focus.logical_bytes)),
                ("Files", focus.files.to_string()),
                of_scan(focus.logical_bytes),
            ],
            row: None,
            movable: !focus.is_root,
        }
    } else {
        return panel.child(
            div()
                .text_size(px(13.))
                .text_color(color(ui::MUTED))
                .child("Pick a file or folder to see its details."),
        );
    };
    let thumbnail = workspace.results.thumbnail_of(&details.path);
    let icon = crate::file_icons::icon_path(details.path.as_os_str(), details.is_folder);
    let preview = div()
        .flex()
        .items_center()
        .justify_center()
        .h(px(150.))
        .flex_none()
        .rounded(px(12.))
        .overflow_hidden()
        .bg(details.preview)
        .map(|preview| match thumbnail {
            Some(thumbnail) => preview.p(px(8.)).child(
                img(thumbnail)
                    .object_fit(gpui_kit::ObjectFit::Contain)
                    .size_full(),
            ),
            None => preview.child(img(icon).size(px(40.))),
        });
    let [first, second, third] = details.stats;
    let scan_for_trash = scan.clone();
    let path_for_trash = details.path.clone();
    let trash = details.movable.then(|| {
        open_file::icon_button(
            "details-trash",
            IconName::Trash,
            Tint::Danger,
            "Move to Trash…",
        )
        .on_click(cx.listener(move |workspace, _, _, cx| match details.row {
            Some(index) => workspace.file_action(RowAction::Trash, index, cx),
            None => workspace.ask_trash(scan_for_trash.clone(), path_for_trash.clone(), cx),
        }))
    });
    let more = details.row.map(|index| {
        open_file::icon_button("details-more", IconName::Info, Tint::Info, "All details").on_click(
            cx.listener(move |workspace, _, _, cx| {
                workspace.file_action(RowAction::Inspect, index, cx)
            }),
        )
    });
    panel
        .child(preview)
        .child(
            div()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(details.name),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_size(px(11.))
                        .text_color(color(ui::MUTED))
                        .child(details.path.display().to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(ui::stat(first.0, first.1))
                .child(ui::stat(second.0, second.1))
                .child(ui::stat(third.0, third.1)),
        )
        .child(
            div()
                .flex()
                .justify_center()
                .gap(px(8.))
                .children(more)
                .children(open_file::icon_buttons("details-open", &details.path))
                .children(trash),
        )
}

fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
