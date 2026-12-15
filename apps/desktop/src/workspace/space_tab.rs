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
const DETAILS_WIDTH: f32 = 372.;
/// The details panel's preview for a folder.
const FOLDER_PREVIEW: u32 = 0xeef0ff;

/// `gutter` is the page's side margin for the window's width.
/// `height` is the window's, for sizing the files table.
pub(super) fn render(
    workspace: &Workspace,
    gutter: f32,
    (width, height): (f32, f32),
    cx: &Context<Workspace>,
) -> AnyElement {
    let has_scan = workspace.results.is_saved() || workspace.scan.report.is_some();
    let mut left = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .pt(px(ui::SAFE_TOP))
        .pl(px(gutter))
        .pr(px(4.))
        .pb(px(ui::SAFE_BOTTOM))
        .children(activity(workspace, cx))
        // The scrolling column's inner width: the window less the details panel and margins.
        .children(capacity_header(
            workspace,
            width - (DETAILS_WIDTH + ui::SHADOW_ROOM - 12. + gutter) - gutter - 4.,
        ))
        .children(workspace.scan.error.clone().map(error_text))
        .child(
            div()
                .font_family(ui::MAP_FONT)
                .child(workspace.space_map.card(cx)),
        );
    if has_scan {
        left = left.child(
            workspace
                .results
                // Leaves room for the floating bars' safe areas and the card's title, chips,
                // header and pager (196 px).
                .files_card(
                    workspace.space_map.folder_name(),
                    height - ui::SAFE_TOP - ui::SAFE_BOTTOM - 196.,
                    cx,
                ),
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
                .track_scroll(&workspace.results.page)
                .child(left),
        )
        .children(has_scan.then(|| {
            div()
                .id("space-details")
                .flex_none()
                .w(px(DETAILS_WIDTH + ui::SHADOW_ROOM - 12. + gutter))
                .h_full()
                .overflow_y_scroll()
                .pt(px(ui::SAFE_TOP))
                // Room for the card's soft shadow, which a scroll area would clip.
                .pl(px(ui::SHADOW_ROOM))
                .pr(px(gutter))
                .pb(px(ui::SAFE_BOTTOM))
                // A new pick is dealt in from the right like a tarot card and turned face up.
                .child(ui::tarot_reveal(
                    details_key(workspace),
                    72.,
                    details(workspace, cx),
                    card_back(),
                ))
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
/// `column` is the scrolling column's inner width, for fitting the axis labels.
fn capacity_header(workspace: &Workspace, column: f32) -> Option<Div> {
    let scan = workspace.results.saved_scan()?;
    let map = &workspace.space_map;
    let scanned = scan.progress.logical_bytes;
    // The big figure is the scanned folder; the disk it lives on goes in the tooltip.
    let disk = map.disk().filter(|disk| disk.capacity_bytes > 0);
    let scale = match disk {
        Some(disk) => Scale::stretched(
            scanned,
            disk.capacity_bytes.saturating_sub(disk.available_bytes),
            disk.capacity_bytes,
        ),
        None => Scale::stretched(scanned, scanned, scanned),
    };
    let disk_line = disk.map_or_else(
        || "Disk space was not read for this scan".to_string(),
        |disk| {
            format!(
                "This disk: {} used of {} · {} free",
                format_bytes(disk.capacity_bytes.saturating_sub(disk.available_bytes)),
                format_bytes(disk.capacity_bytes),
                format_bytes(disk.available_bytes),
            )
        },
    );
    let root_name = scan.root.file_name().map_or_else(
        || scan.root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let facts = summary_line(scan.progress, scan.cancelled, scan.large_file_count);

    // The scanned folder's own space is drawn wide and the rest of the disk squeezed, like a
    // broken axis, so a small folder on a big disk still shows where its space went.
    let mut bar = div()
        .flex()
        .w_full()
        .h(px(8.))
        .rounded_full()
        .overflow_hidden()
        .bg(color(ui::ROW_LINE));
    let mut drawn = 0.0_f32;
    for (position, ((name, bytes), hex)) in
        map.root_entries().iter().zip(CAPACITY_COLORS).enumerate()
    {
        let width = scale.width(*bytes, scanned);
        if width <= 0.0 {
            continue;
        }
        drawn += width;
        bar = bar.child(ui::with_tooltip(
            div()
                .id(("capacity", position))
                .h_full()
                .w(relative(width))
                .min_w(px(3.))
                .bg(color(hex)),
            format!("{name} · {}", format_bytes(*bytes)),
        ));
    }
    // Whatever the largest boxes leave of the folder, then the rest of the disk.
    let folder_rest = (scale.position(scanned) - drawn).max(0.0);
    if folder_rest > 0.0 {
        bar = bar.child(div().h_full().w(relative(folder_rest)).bg(color(0xc7d2fe)));
    }
    if let Some(disk) = disk {
        let used = disk.capacity_bytes.saturating_sub(disk.available_bytes);
        let other = scale.position(used) - scale.position(scanned);
        if other > 0.0 {
            bar = bar.child(ui::with_tooltip(
                div()
                    .id("capacity-other")
                    .h_full()
                    .w(relative(other))
                    .bg(color(ui::CONTROL_BORDER)),
                format!(
                    "Everything else on this disk · {}",
                    format_bytes(used.saturating_sub(scanned))
                ),
            ));
        }
        bar = bar.child(ui::with_tooltip(
            div().id("capacity-free").h_full().flex_1(),
            format!("Free · {}", format_bytes(disk.available_bytes)),
        ));
    }
    // The axis ticks show only while the pointer is over the bar.
    let mut ticks = div()
        .relative()
        .w_full()
        .h(px(18.))
        .mt(px(4.))
        .opacity(0.)
        .group_hover("capacity-bar", |ticks| ticks.opacity(1.));
    for (tick, hangs_left) in fitted_ticks(&scale.ticks(), axis_width(column, scanned)) {
        let label = div()
            .text_size(px(10.))
            .text_color(color(ui::MUTED))
            .whitespace_nowrap()
            .child(format_bytes(tick.bytes));
        let mark = div().w(px(1.)).h(px(4.)).bg(color(ui::FAINT));
        // A label near the right end hangs left from its mark, so it stays over the bar.
        let placed = if hangs_left {
            div()
                .absolute()
                .right(relative(1. - tick.position))
                .flex()
                .flex_col()
                .items_end()
                .child(mark)
                .child(label)
        } else {
            div()
                .absolute()
                .left(relative(tick.position))
                .flex()
                .flex_col()
                .child(mark)
                .child(label)
        };
        ticks = ticks.child(placed);
    }
    let axis = div()
        .id("capacity-axis")
        .group("capacity-bar")
        .flex_1()
        .flex_basis(px(320.))
        .pt(px(10.))
        .child(bar)
        .child(ticks);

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
                .child(ui::with_tooltip(
                    div()
                        .id("capacity-figure")
                        .flex()
                        .items_baseline()
                        .gap(px(6.))
                        .child(
                            div()
                                .font_family(ui::HEADING_FONT)
                                .text_size(px(28.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format_bytes(scanned)),
                        )
                        .child(div().text_color(color(ui::MUTED)).child("in this folder")),
                    disk_line,
                )),
        )
        .child(axis);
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

/// A tick under the capacity bar: where it sits (0..1) and the bytes it marks.
#[derive(Debug, PartialEq, Clone, Copy)]
struct Tick {
    position: f32,
    bytes: u64,
}

/// An axis label's width in px: 10 px Monaspace advances 6 px a character.
fn label_width(bytes: u64) -> f32 {
    format_bytes(bytes).chars().count() as f32 * 6.
}
/// Space kept between neighbouring axis labels, in px.
const LABEL_GAP: f32 = 10.;
/// The axis's flex basis; it wraps under the figure rather than grow narrower.
const AXIS_BASIS: f32 = 320.;

/// The capacity axis's width in a `column` this wide. It shares the row with the big
/// figure (28 px digits, then "in this folder" at 14 px) and a 24 px gap, and wraps onto
/// its own line, at full width, once that leaves it less than its basis.
fn axis_width(column: f32, scanned: u64) -> f32 {
    let figure = format_bytes(scanned).chars().count() as f32 * 16.8 + 6. + 14. * 8.4;
    let beside = column - 24. - figure;
    if beside >= AXIS_BASIS { beside } else { column }
}

/// The ticks whose labels fit side by side on an axis `width` px wide, left to right, each
/// with whether its label hangs left from its mark (near the right end). A tick that would
/// touch the label before it is left out.
fn fitted_ticks(ticks: &[Tick], width: f32) -> Vec<(Tick, bool)> {
    let mut fitted = Vec::new();
    let mut end = f32::NEG_INFINITY;
    for &tick in ticks {
        let label = label_width(tick.bytes);
        let at = tick.position * width;
        let hangs_left = at + label > width;
        let start = if hangs_left { at - label } else { at };
        if start >= end + LABEL_GAP {
            fitted.push((tick, hangs_left));
            end = start + label;
        }
    }
    fitted
}

/// A broken-axis scale for the capacity bar. The scanned folder gets most of the width,
/// in small even steps; the rest of the used disk and the free space share what is left,
/// in big steps. Each zone is linear inside.
#[derive(Debug)]
struct Scale {
    /// Zone ends in bytes and in bar width: scanned folder, rest of used, free.
    bytes: [u64; 3],
    widths: [f32; 3],
}

impl Scale {
    /// Bar width the scanned folder gets when the disk is much bigger than it.
    const FOLDER_WIDTH: f32 = 0.6;
    /// The narrowest a non-empty outer zone is drawn.
    const MIN_ZONE: f32 = 0.08;

    fn stretched(scanned: u64, used: u64, capacity: u64) -> Self {
        let used = used.max(scanned);
        let capacity = capacity.max(used).max(1);
        let linear = |bytes: u64| bytes as f32 / capacity as f32;
        let mut folder =
            linear(scanned).max(Self::FOLDER_WIDTH.min(if scanned > 0 { 1.0 } else { 0.0 }));
        let other_bytes = used - scanned;
        let free_bytes = capacity - used;
        let outer = |bytes: u64| if bytes > 0 { Self::MIN_ZONE } else { 0.0 };
        // Leave room for the outer zones' minimum widths.
        folder = folder.min(1.0 - outer(other_bytes) - outer(free_bytes));
        let left = 1.0 - folder;
        let outer_total = (other_bytes + free_bytes).max(1) as f32;
        let mut other = left * other_bytes as f32 / outer_total;
        let mut free = left - other;
        if other_bytes > 0 && other < Self::MIN_ZONE {
            other = Self::MIN_ZONE;
            free = left - other;
        } else if free_bytes > 0 && free < Self::MIN_ZONE {
            free = Self::MIN_ZONE;
            other = left - free;
        }
        Self {
            bytes: [scanned, used, capacity],
            widths: [folder, other, free],
        }
    }

    /// Where `bytes` from the start of the bar falls, 0..1.
    fn position(&self, bytes: u64) -> f32 {
        let mut start_bytes = 0;
        let mut start = 0.0;
        for (end_bytes, width) in self.bytes.into_iter().zip(self.widths) {
            if bytes <= end_bytes {
                let span = (end_bytes - start_bytes).max(1) as f32;
                return start + width * (bytes - start_bytes) as f32 / span;
            }
            start_bytes = end_bytes;
            start += width;
        }
        1.0
    }

    /// The width of a part of the scanned folder.
    fn width(&self, bytes: u64, scanned: u64) -> f32 {
        if scanned == 0 {
            return 0.0;
        }
        self.widths[0] * (bytes.min(scanned) as f32 / scanned as f32)
    }

    /// Quarter steps across the folder, then the ends of the outer zones.
    fn ticks(&self) -> Vec<Tick> {
        let [scanned, used, capacity] = self.bytes;
        let mut ticks: Vec<Tick> = (0..=4)
            .map(|quarter| scanned / 4 * quarter + if quarter == 4 { scanned % 4 } else { 0 })
            .map(|bytes| Tick {
                position: self.position(bytes),
                bytes,
            })
            .collect();
        for bytes in [used, capacity] {
            let position = self.position(bytes);
            // Skip a tick that would sit on top of the one before it.
            if ticks
                .last()
                .is_none_or(|last| position - last.position >= 0.07)
            {
                ticks.push(Tick { position, bytes });
            }
        }
        ticks
    }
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
/// The details card's back, shown while it is dealt in: warm black with the logo.
fn card_back() -> Div {
    div()
        .relative()
        .size_full()
        .rounded(px(ui::SOFT_RADIUS))
        .bg(color(ui::WARM_INK))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(76.))
                        .rounded_full()
                        .bg(color(ui::WHITE))
                        .child(gpui_kit::img(crate::assets::CLINICAL_LOGO).size(px(40.))),
                ),
        )
}

/// Which item the details card shows, so a new pick replays its entrance.
fn details_key(workspace: &Workspace) -> usize {
    use std::hash::{Hash as _, Hasher as _};
    let shown = workspace
        .results
        .selected_file()
        .map(|(_, _, file)| file.path.clone())
        .or_else(|| workspace.space_map.focus().map(|focus| focus.path));
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    shown.hash(&mut hasher);
    hasher.finish() as usize
}

fn details(workspace: &Workspace, cx: &Context<Workspace>) -> Div {
    let panel = ui::soft_card()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(14.))
        .p(px(18.));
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
    // What Claude said about this item, when it is the one Claude pointed at.
    let claude = workspace
        .ai_tour
        .as_ref()
        .filter(|(path, _)| *path == details.path)
        .map(|(_, note)| {
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(12.))
                .rounded(px(ui::CONTROL_RADIUS))
                .bg(color(ui::SELECTED))
                .child(ui::claude_chip("details-claude", "pointed at this item"))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(color(ui::INK))
                        .child(note.clone()),
                )
        });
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
        .children(claude)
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
                        .font_family(ui::PATH_FONT)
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

#[cfg(test)]
mod scale_tests {
    use super::Scale;

    const GIB: u64 = 1 << 30;

    #[test]
    fn a_small_folder_gets_most_of_the_bar_and_the_disk_is_squeezed() {
        // 2 GiB scanned on a 1000 GiB disk with 500 GiB used.
        let scale = Scale::stretched(2 * GIB, 500 * GIB, 1000 * GIB);
        assert!((scale.position(2 * GIB) - Scale::FOLDER_WIDTH).abs() < 1e-4);
        // Inside the folder the steps are even.
        assert!((scale.position(GIB) - Scale::FOLDER_WIDTH / 2.0).abs() < 1e-4);
        assert!((scale.position(1000 * GIB) - 1.0).abs() < 1e-4);
        // Both outer zones stay visible.
        assert!(scale.widths[1] >= Scale::MIN_ZONE && scale.widths[2] >= Scale::MIN_ZONE);
        let ticks = scale.ticks();
        assert_eq!(ticks.first().map(|tick| tick.bytes), Some(0));
        assert_eq!(ticks.last().map(|tick| tick.bytes), Some(1000 * GIB));
        assert!(
            ticks
                .windows(2)
                .all(|pair| pair[0].position < pair[1].position)
        );
    }

    #[test]
    fn a_folder_bigger_than_the_stretch_keeps_its_true_share() {
        let scale = Scale::stretched(800 * GIB, 900 * GIB, 1000 * GIB);
        assert!((scale.position(800 * GIB) - 0.8).abs() < 1e-4);
        // Without a disk reading the folder fills the bar.
        let alone = Scale::stretched(5 * GIB, 5 * GIB, 5 * GIB);
        assert!((alone.position(5 * GIB) - 1.0).abs() < 1e-4);
    }
}

#[cfg(test)]
mod tests {
    use super::{Tick, fitted_ticks};

    fn ticks(positions: &[f32]) -> Vec<Tick> {
        positions
            .iter()
            .map(|&position| Tick {
                position,
                bytes: 1_500_000,
            })
            .collect()
    }

    #[test]
    fn axis_labels_never_overlap_on_a_narrow_bar() {
        let all = ticks(&[0., 0.2, 0.4, 0.6, 0.8, 0.87, 1.]);
        // Wide enough for every label.
        assert_eq!(fitted_ticks(&all, 1200.).len(), 7);
        // Half-screen: labels (about 54 px) that would touch are left out.
        let narrow = fitted_ticks(&all, 320.);
        assert!(narrow.len() < 7);
        for pair in narrow.windows(2) {
            let start = |(tick, hangs): (Tick, bool)| {
                tick.position * 320.
                    - if hangs {
                        super::label_width(tick.bytes)
                    } else {
                        0.
                    }
            };
            assert!(start(pair[1]) - start(pair[0]) >= super::label_width(pair[0].0.bytes));
        }
        // The right end's label hangs left, inside the bar.
        assert!(fitted_ticks(&ticks(&[1.]), 320.)[0].1);
    }
}
