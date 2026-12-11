//! The History tab: saved scans and moved or restored items in one list, newest first.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::Workspace;
use super::history::History;
use super::scan::{count, format_bytes};
use super::ui::{self, Variant, color};

/// The soft pink behind a moved item's trash icon.
const MOVED_ICON_BG: u32 = 0xfdeef6;

pub(super) fn render(workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let can_scan = workspace.can_start_scan();
    let locked = workspace.cleanup_blocked();
    // Both lists arrive newest first; merge them by time.
    let mut entries: Vec<(i64, Div)> = Vec::new();
    for scan in workspace.history.scans() {
        let name = scan.root.file_name().map_or_else(
            || scan.root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let mut detail = format!(
            "{} · {}",
            count(scan.progress.files, "file"),
            format_bytes(scan.progress.logical_bytes)
        );
        if scan.cancelled {
            detail.push_str(" · cancelled");
        }
        entries.push((
            scan.started_unix_ms,
            row(
                IconName::Search,
                ui::TRACK,
                format!("Scanned {name}"),
                detail,
                scan.started_unix_ms,
                History::scan_actions(scan, can_scan, cx),
            ),
        ));
    }
    for item in workspace.cleanup.recovery() {
        let source = &item.entry.source;
        let name = source.file_name().map_or_else(
            || source.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let place = source
            .parent()
            .map_or_else(String::new, |parent| format!(" · {}", parent.display()));
        entries.push((
            item.created_unix_ms,
            row(
                IconName::Trash,
                MOVED_ICON_BG,
                name,
                format!("{}{place}", format_bytes(item.entry.proof.logical_bytes)),
                item.created_unix_ms,
                workspace.cleanup.recovery_actions(item, locked, cx),
            ),
        ));
    }
    entries.sort_by_key(|(when, _)| std::cmp::Reverse(*when));

    let loading = workspace.history.loading;
    let message = if let Some(error) = &workspace.history.error {
        Some(error.clone())
    } else if entries.is_empty() {
        Some(
            if loading {
                "Loading…"
            } else {
                "Nothing yet. Scans and moved items show up here."
            }
            .into(),
        )
    } else {
        None
    };
    let more = workspace.history.has_more() || workspace.cleanup.has_more_recovery();
    let scans_loaded = workspace.history.scans().len() as u64;
    let moves_loaded = workspace.cleanup.recovery().len() as u64;
    let scans_more = workspace.history.has_more();
    let moves_more = workspace.cleanup.has_more_recovery();

    let last = entries.len().saturating_sub(1);
    let mut list = ui::card().flex().flex_col().overflow_hidden();
    for (index, (_, entry)) in entries.into_iter().enumerate() {
        list = list.child(entry.when(index < last || more, |entry| {
            entry.border_b_1().border_color(color(ui::ROW_LINE))
        }));
    }
    if let Some(message) = message {
        list = list.child(
            div()
                .px(px(16.))
                .py(px(24.))
                .text_size(px(13.))
                .text_color(color(ui::MUTED))
                .text_center()
                .child(message),
        );
    }
    if more {
        list = list.child(div().flex().justify_center().py(px(10.)).child({
            let button = ui::button("history-more", "Load more", Variant::Ghost, !loading, true);
            if loading {
                button
            } else {
                button.on_click(cx.listener(move |workspace, _, _, cx| {
                    if scans_more {
                        workspace.history.load(scans_loaded, cx);
                    }
                    if moves_more {
                        workspace.cleanup.load(moves_loaded, cx);
                    }
                }))
            }
        }));
    }

    div()
        .id("history-tab")
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(880.))
                .mx_auto()
                .px(px(20.))
                .py(px(24.))
                .gap(px(12.))
                .child(ui::title("History").mb(px(4.)))
                .child(list),
        )
        .into_any_element()
}

/// One History row: round icon, title over detail, time and the row's actions.
fn row(
    icon: IconName,
    icon_bg: u32,
    title: String,
    detail: String,
    when_ms: i64,
    actions: Div,
) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .py(px(14.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(32.))
                .rounded_full()
                .bg(color(icon_bg))
                .text_color(color(ui::TEXT))
                .child(Icon::new(icon).small()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(240.))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(color(ui::MUTED))
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(detail),
                ),
        )
        .child(ui::caption(when(when_ms)).flex_none())
        .child(actions)
}

/// A short local date and time, such as "Dec 11, 14:05".
fn when(unix_ms: i64) -> String {
    jiff::Timestamp::from_millisecond(unix_ms)
        .map(|time| {
            time.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%b %-d, %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| "—".into())
}
