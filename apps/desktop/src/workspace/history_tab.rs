//! The History tab: saved scans and moved or restored items in one list, newest first,
//! one card per month, narrowed by the tab's own search and folder and type filters.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, deferred, div, point, px,
};

use std::path::{Path, PathBuf};

use super::Workspace;
use super::history::{FilterMenu, History};
use super::results::menu_row;
use super::scan::{count, format_bytes};
use super::ui::{self, Variant, color};

/// The soft pink behind a moved item's trash icon.
const MOVED_ICON_BG: u32 = 0xfdeef6;

pub(super) fn render(workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let can_scan = workspace.can_start_scan();
    let locked = workspace.cleanup_blocked();
    let history = &workspace.history;
    let search = workspace
        .history_search
        .read(cx)
        .value()
        .trim()
        .to_lowercase();
    let matches =
        |path: &Path| search.is_empty() || path.to_string_lossy().to_lowercase().contains(&search);
    let in_range = |unix_ms: i64| {
        let month = month_key(unix_ms);
        history.from_month.is_none_or(|from| month >= from)
            && history.to_month.is_none_or(|to| month <= to)
    };
    // Both lists arrive newest first; merge them by time.
    let mut entries: Vec<(i64, Div)> = Vec::new();
    for scan in history.scans() {
        let shown = history.file_type.is_none()
            && in_range(scan.started_unix_ms)
            && history
                .folder
                .as_ref()
                .is_none_or(|folder| &scan.root == folder)
            && matches(&scan.root);
        if !shown {
            continue;
        }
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
                format!("Scanned {}", file_name(&scan.root)),
                detail,
                scan.started_unix_ms,
                History::scan_actions(scan, can_scan, cx),
            ),
        ));
    }
    for item in workspace.cleanup.recovery() {
        let source = &item.entry.source;
        let shown = in_range(item.created_unix_ms)
            && history
                .folder
                .as_ref()
                .is_none_or(|folder| source.starts_with(folder))
            && history
                .file_type
                .is_none_or(|kind| scan_engine::file_type(source) == kind)
            && matches(source);
        if !shown {
            continue;
        }
        let place = source
            .parent()
            .map_or_else(String::new, |parent| format!(" · {}", parent.display()));
        entries.push((
            item.created_unix_ms,
            row(
                IconName::Trash,
                MOVED_ICON_BG,
                file_name(source),
                format!("{}{place}", format_bytes(item.entry.proof.logical_bytes)),
                item.created_unix_ms,
                workspace.cleanup.recovery_actions(item, locked, cx),
            ),
        ));
    }
    entries.sort_by_key(|(when, _)| std::cmp::Reverse(*when));

    let loading = history.loading;
    let any_filter = history.folder.is_some()
        || history.file_type.is_some()
        || history.from_month.is_some()
        || history.to_month.is_some();
    let filtered = !search.is_empty() || any_filter;
    let message = if let Some(error) = &history.error {
        Some(error.clone())
    } else if entries.is_empty() {
        Some(
            if loading {
                "Loading…"
            } else if filtered {
                "Nothing matches these filters"
            } else {
                "Nothing yet. Scans and moved items show up here."
            }
            .into(),
        )
    } else {
        None
    };
    let more = history.has_more() || workspace.cleanup.has_more_recovery();
    let scans_loaded = history.scans().len() as u64;
    let moves_loaded = workspace.cleanup.recovery().len() as u64;
    let scans_more = history.has_more();
    let moves_more = workspace.cleanup.has_more_recovery();

    // One card per month, under a "December 2026" heading.
    let mut months: Vec<(String, Vec<Div>)> = Vec::new();
    for (when_ms, entry) in entries {
        let label = month(when_ms);
        match months.last_mut() {
            Some((current, rows)) if *current == label => rows.push(entry),
            _ => months.push((label, vec![entry])),
        }
    }
    let mut list = div().flex().flex_col().gap(px(8.));
    for (label, rows) in months {
        let last = rows.len().saturating_sub(1);
        let mut card = ui::card().flex().flex_col().overflow_hidden();
        for (index, entry) in rows.into_iter().enumerate() {
            card = card.child(entry.when(index < last, |entry| {
                entry.border_b_1().border_color(color(ui::ROW_LINE))
            }));
        }
        list = list
            .child(
                div()
                    .pt(px(8.))
                    .px(px(4.))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(ui::MUTED))
                    .child(label),
            )
            .child(card);
    }
    if let Some(message) = message {
        list = list.child(
            ui::card()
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

    // Scrolling notifies this view, so the button follows the scroll position.
    let scrolled = history.scroll.offset().y < px(-1.);
    let to_top = scrolled.then(|| {
        ui::with_tooltip(
            div()
                .id("history-to-top")
                .absolute()
                .right(px(24.))
                .bottom(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .size(px(40.))
                .rounded_full()
                .bg(color(ui::WHITE))
                .border_1()
                .border_color(color(ui::CONTROL_BORDER))
                .shadow_md()
                .text_color(color(ui::INK))
                .cursor_pointer()
                .hover(|button| button.bg(color(ui::SURFACE)))
                .child(Icon::new(IconName::ArrowUp).small()),
            "Back to top",
        )
        .on_click(cx.listener(|workspace, _, _, cx| {
            workspace.history.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }))
    });
    let filters = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(8.))
        .child(ui::title("History"))
        .child(div().flex_1())
        .child(month_filter(workspace, FilterMenu::From, cx))
        .child(month_filter(workspace, FilterMenu::To, cx))
        .child(folder_filter(workspace, cx))
        .child(type_filter(workspace, cx))
        .when(any_filter, |bar| {
            bar.child(
                ui::button("history-clear", "Clear", Variant::Quiet, true, true).on_click(
                    cx.listener(|workspace, _, _, cx| {
                        let history = &mut workspace.history;
                        history.folder = None;
                        history.file_type = None;
                        history.from_month = None;
                        history.to_month = None;
                        cx.notify();
                    }),
                ),
            )
        });
    let page = div()
        .id("history-tab")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&history.scroll)
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(960.))
                .mx_auto()
                .px(px(20.))
                .pt(px(ui::SAFE_TOP))
                .pb(px(ui::SAFE_BOTTOM))
                .gap(px(4.))
                .child(filters)
                .child(list),
        );
    div()
        .relative()
        .size_full()
        .child(page)
        .children(to_top)
        .into_any_element()
}

/// A "From" or "To" month: every month that has entries, newest first.
fn month_filter(workspace: &Workspace, which: FilterMenu, cx: &Context<Workspace>) -> Div {
    let mut months: Vec<i32> = workspace
        .history
        .scans()
        .iter()
        .map(|scan| month_key(scan.started_unix_ms))
        .chain(
            workspace
                .cleanup
                .recovery()
                .iter()
                .map(|item| month_key(item.created_unix_ms)),
        )
        .collect();
    months.sort_unstable_by(|a, b| b.cmp(a));
    months.dedup();
    let from = which == FilterMenu::From;
    let chosen = if from {
        workspace.history.from_month
    } else {
        workspace.history.to_month
    };
    let label = match chosen {
        Some(month) => format!(
            "{} {}",
            if from { "From" } else { "To" },
            month_label(month)
        ),
        None if from => "From any month".into(),
        None => "To now".into(),
    };
    let options = months
        .into_iter()
        .map(|month| {
            let pick: Pick = Box::new(move |history: &mut History| {
                // Keep the range the right way round.
                if from {
                    history.from_month = Some(month);
                    if history.to_month.is_some_and(|to| to < month) {
                        history.to_month = Some(month);
                    }
                } else {
                    history.to_month = Some(month);
                    if history.from_month.is_some_and(|start| start > month) {
                        history.from_month = Some(month);
                    }
                }
            });
            (month_label(month), None, pick)
        })
        .collect();
    let clear: Pick = if from {
        Box::new(|history: &mut History| history.from_month = None)
    } else {
        Box::new(|history: &mut History| history.to_month = None)
    };
    dropdown(
        if from { "history-from" } else { "history-to" },
        which,
        IconName::Calendar,
        label,
        clear,
        if from { "Any month" } else { "Now" },
        options,
        workspace,
        cx,
    )
}

/// The local year and month of a time as `year * 12 + month - 1`, so months compare.
fn month_key(unix_ms: i64) -> i32 {
    jiff::Timestamp::from_millisecond(unix_ms)
        .map(|time| {
            let date = time.to_zoned(jiff::tz::TimeZone::system()).date();
            i32::from(date.year()) * 12 + i32::from(date.month()) - 1
        })
        .unwrap_or(0)
}

/// "Dec 2026" for a month key.
fn month_label(month: i32) -> String {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{} {}",
        NAMES[month.rem_euclid(12) as usize],
        month.div_euclid(12)
    )
}

/// The folder filter: every root a saved scan covered, newest first.
fn folder_filter(workspace: &Workspace, cx: &Context<Workspace>) -> Div {
    let mut roots: Vec<PathBuf> = Vec::new();
    for scan in workspace.history.scans() {
        if !roots.contains(&scan.root) {
            roots.push(scan.root.clone());
        }
    }
    let label = workspace
        .history
        .folder
        .as_deref()
        .map_or_else(|| "All folders".to_string(), file_name);
    let options = roots
        .into_iter()
        .map(|root| {
            let name = file_name(&root);
            let tip = root.display().to_string();
            (
                name,
                Some(tip),
                Box::new(move |history: &mut History| history.folder = Some(root.clone())) as Pick,
            )
        })
        .collect();
    dropdown(
        "history-folder",
        FilterMenu::Folder,
        IconName::FolderOpen,
        label,
        Box::new(|history: &mut History| history.folder = None),
        "All folders",
        options,
        workspace,
        cx,
    )
}

/// The file-type filter: the types of the moved items loaded so far.
fn type_filter(workspace: &Workspace, cx: &Context<Workspace>) -> Div {
    let mut kinds: Vec<&'static str> = workspace
        .cleanup
        .recovery()
        .iter()
        .map(|item| scan_engine::file_type(&item.entry.source))
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    let label = workspace
        .history
        .file_type
        .unwrap_or("All types")
        .to_string();
    let options = kinds
        .into_iter()
        .map(|kind| {
            (
                kind.to_string(),
                None,
                Box::new(move |history: &mut History| history.file_type = Some(kind)) as Pick,
            )
        })
        .collect();
    dropdown(
        "history-type",
        FilterMenu::Type,
        IconName::File,
        label,
        Box::new(|history: &mut History| history.file_type = None),
        "All types",
        options,
        workspace,
        cx,
    )
}

/// What choosing a filter option does.
type Pick = Box<dyn Fn(&mut History)>;

/// A filter button that opens a menu of options, with "All …" first.
#[allow(clippy::too_many_arguments)]
fn dropdown(
    id: &'static str,
    which: FilterMenu,
    icon: IconName,
    label: String,
    clear: Pick,
    all: &'static str,
    options: Vec<(String, Option<String>, Pick)>,
    workspace: &Workspace,
    cx: &Context<Workspace>,
) -> Div {
    let open = workspace.history.menu == Some(which);
    let button = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .h(px(32.))
        .px(px(10.))
        .max_w(px(220.))
        .rounded(px(ui::CONTROL_RADIUS))
        .border_1()
        .border_color(color(ui::CONTROL_BORDER))
        .bg(color(ui::WHITE))
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|button| button.bg(color(ui::SUBTLE)))
        .child(Icon::new(icon).small().text_color(color(ui::MUTED)))
        .child(
            div()
                .min_w(px(0.))
                .text_ellipsis()
                .whitespace_nowrap()
                .overflow_hidden()
                .child(label),
        )
        .child(
            Icon::new(IconName::ChevronDown)
                .small()
                .text_color(color(ui::MUTED)),
        )
        .on_click(cx.listener(move |workspace, _, _, cx| {
            let history = &mut workspace.history;
            history.menu = if history.menu == Some(which) {
                None
            } else {
                Some(which)
            };
            cx.notify();
        }));
    let menu = open.then(|| {
        let choose = |row_id: (&'static str, usize), text: String, pick: Pick| {
            menu_row(row_id)
                .child(
                    div()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(text),
                )
                .on_click(cx.listener(move |workspace, _, _, cx| {
                    pick(&mut workspace.history);
                    workspace.history.menu = None;
                    cx.notify();
                }))
        };
        let mut menu = div()
            .id((id, 0usize))
            .absolute()
            .right_0()
            .top(px(38.))
            .w(px(240.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .p(px(6.))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .border_1()
            .border_color(color(ui::BORDER))
            .bg(color(ui::WHITE))
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(move |workspace, _, _, cx| {
                if workspace.history.menu == Some(which) {
                    workspace.history.menu = None;
                    cx.notify();
                }
            }))
            .child(choose((id, 1), all.to_string(), clear));
        if options.is_empty() {
            menu = menu.child(
                div()
                    .px(px(8.))
                    .py(px(7.))
                    .child(ui::caption("Nothing to pick yet")),
            );
        }
        for (index, (text, tip, pick)) in options.into_iter().enumerate() {
            let row = choose((id, index + 2), text, pick);
            menu = menu.child(match tip {
                Some(tip) => ui::with_tooltip(row, tip),
                None => row,
            });
        }
        menu
    });
    div()
        .relative()
        .child(button)
        .children(menu.map(|menu| deferred(ui::pop_in("history-menu", menu)).with_priority(1)))
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The local month and year, such as "December 2026".
fn month(unix_ms: i64) -> String {
    jiff::Timestamp::from_millisecond(unix_ms)
        .map(|time| {
            time.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%B %Y")
                .to_string()
        })
        .unwrap_or_else(|_| "Undated".into())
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

#[cfg(test)]
mod tests {
    use super::month_label;

    #[test]
    fn month_keys_read_as_month_and_year() {
        assert_eq!(month_label(2026 * 12 + 11), "Dec 2026");
        assert_eq!(month_label(2027 * 12), "Jan 2027");
    }
}
