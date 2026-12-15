//! The Space tab's Files card: the saved scan's files a page at a time, filtered by the
//! top-bar search, type and age chips and the folder scope, in a hand-drawn table.

mod export;
mod file_table;
mod inspector;
mod saved;

use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, FontWeight, Image,
    ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _, ScrollStrategy,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, UniformListScrollHandle,
    Window, deferred, div, img, px, uniform_list,
};
use gpui_kit::{DispatchPhase, HitboxBehavior, Pixels, ScrollEvent, ScrollHandle, canvas, point};

use super::Workspace;
use super::scan::{LARGE_FILE_BYTES, ScanReport, format_bytes};
use super::ui::{self, Variant, color};
pub(super) use file_table::{FileColumn, RowAction};
use file_table::{FileRows, share_label, visible_columns};
use saved::{PAGE_SIZE, SavedResults};
use scan_engine::{FileRecord, ScanProgress, image_preview, is_hashable_image};
use scan_store::{FileFilter, FileSort, SavedScan};

/// Ages are measured from the scan's start, like cleanup candidates.
const AGE_OPTIONS: [(&str, u64); 2] = [("Older than 30 days", 30), ("Older than 1 year", 365)];
/// Two text lines: the name and its folder.
const ROW_HEIGHT: f32 = 52.;
/// The table scrolls inside after this many rows; the page scrolls around it.
const VISIBLE_ROWS: usize = 10;
const ACTIONS_WIDTH: f32 = 44.;
const CELL_PADDING: f32 = 14.;

pub(super) struct Results {
    input: Entity<InputState>,
    rows: FileRows,
    saved: Option<SavedResults>,
    /// The visible columns, in `FileColumn::ALL` order.
    columns: Vec<FileColumn>,
    columns_open: bool,
    /// The store order, chosen by clicking a column header.
    sort: FileSort,
    file_type: Option<&'static str>,
    age_days: Option<u64>,
    /// Whether the table lists only the Space Map's open folder.
    folder_scope: bool,
    /// The Space Map's open folder.
    scope_folder: Option<PathBuf>,
    exporting: bool,
    /// The saved file picked in the table, by position in `saved.files`.
    selected: Option<usize>,
    /// The saved file shown in the details dialog, by position in `saved.files`.
    detail: Option<usize>,
    list: UniformListScrollHandle,
    /// The Space tab's own scroll, chained with the table's: see `chain_scroll`.
    pub(super) page: ScrollHandle,
    /// The table's sideways scroll, shown by an always-visible scrollbar.
    pub(super) sideways: ScrollHandle,
    /// A bounded thumbnail of the picked image, by its path. GPUI never decodes the file.
    thumbnail: Option<(PathBuf, Arc<Image>)>,
    thumbnail_request: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Results {
    pub(super) fn is_saved(&self) -> bool {
        self.saved.is_some()
    }

    /// Scrolls the files table to a row, for the smoke run.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn scroll_files_to(&self, row: usize) {
        self.list.scroll_to_item(row, ScrollStrategy::Top);
    }

    /// Reloads or filters the files for the search box's current text.
    pub(super) fn search_changed(&mut self, cx: &mut Context<Workspace>) {
        if self.saved.is_some() {
            self.load_page(0, true, cx);
        } else {
            let query = self.input.read(cx).value().to_string();
            self.rows.filter(&query);
        }
    }

    /// The file search, shown in the top bar.
    pub(super) fn search_input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub(super) fn saved_scan(&self) -> Option<&SavedScan> {
        self.saved.as_ref().map(|saved| &saved.scan)
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find any file, type or folder"));
        let search = cx.subscribe(&input, |workspace, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                // The Space tab's search: the files table and the Space Map's boxes follow it.
                let query = input.read(cx).value();
                workspace.space_map.search_for(query.trim());
                workspace.results.search_changed(cx);
                cx.notify();
            }
        });
        Self {
            input,
            rows: FileRows::empty(),
            saved: None,
            columns: FileColumn::DEFAULT.to_vec(),
            columns_open: false,
            sort: FileSort::Largest,
            file_type: None,
            age_days: None,
            folder_scope: true,
            scope_folder: None,
            exporting: false,
            selected: None,
            detail: None,
            list: UniformListScrollHandle::new(),
            page: ScrollHandle::new(),
            sideways: ScrollHandle::new(),
            thumbnail: None,
            thumbnail_request: None,
            _subscriptions: vec![search],
        }
    }

    /// The search, chips, scope and sort as a store query.
    fn file_filter(
        &self,
        scan: &SavedScan,
        duplicates_only: bool,
        cx: &App,
    ) -> io::Result<FileFilter> {
        let folder = self
            .scoped_folder(scan)
            .filter(|_| self.folder_scope)
            .map(Path::to_path_buf);
        Ok(FileFilter {
            search: self.input.read(cx).value().to_string(),
            file_type: self.file_type,
            modified_before: age_cutoff(scan, self.age_days)?,
            sort: self.sort,
            duplicates_only,
            folder,
        })
    }

    /// Shows the given table columns (Name always stays).
    pub(super) fn set_columns(&mut self, shown: &[FileColumn], cx: &mut Context<Workspace>) {
        self.columns = visible_columns(shown);
        cx.notify();
    }

    pub(super) fn columns(&self, _: &App) -> Vec<FileColumn> {
        self.columns.clone()
    }

    /// The Space Map's folder when it is inside `scan` and narrower than the whole scan,
    /// which needs no folder range.
    fn scoped_folder(&self, scan: &SavedScan) -> Option<&Path> {
        self.scope_folder
            .as_deref()
            .filter(|folder| folder.starts_with(&scan.root) && *folder != scan.root)
    }

    /// Follows the Space Map into `folder`; the table reloads when scoped to it.
    pub(super) fn follow_folder(&mut self, folder: &Path, cx: &mut Context<Workspace>) {
        let Some(scan) = self.saved_scan() else {
            self.scope_folder = Some(folder.to_path_buf());
            return;
        };
        let before = self.scoped_folder(scan).map(Path::to_path_buf);
        self.scope_folder = Some(folder.to_path_buf());
        let changed =
            self.saved_scan().and_then(|scan| self.scoped_folder(scan)) != before.as_deref();
        if changed && self.folder_scope {
            self.load_page(0, false, cx);
        }
    }

    pub(super) fn show_scan(&mut self, report: &ScanReport, cx: &mut Context<Workspace>) {
        if let Some(scan) = &report.saved {
            self.open_saved(scan.clone(), cx);
            return;
        }
        self.saved = None;
        let query = self.input.read(cx).value();
        let rows = FileRows::from_files(
            &report.root,
            &report.largest_files,
            LARGE_FILE_BYTES,
            report.summary.progress.logical_bytes,
            &query,
            None,
        );
        self.replace_rows(rows, cx);
    }

    fn replace_rows(&mut self, rows: FileRows, cx: &mut Context<Workspace>) {
        self.detail = None;
        self.selected = None;
        self.rows = rows;
        if !self.rows.matches.is_empty() {
            self.list.scroll_to_item(0, ScrollStrategy::Top);
        }
        cx.notify();
    }

    /// Rows for a longer list of the same files: the pick and scroll position stay.
    fn append_rows(&mut self, rows: FileRows, cx: &mut Context<Workspace>) {
        self.rows = rows;
        cx.notify();
    }

    /// The saved file picked in the table and its scan, for the details panel.
    pub(super) fn selected_file(&self) -> Option<(usize, &SavedScan, &FileRecord)> {
        let saved = self.saved.as_ref()?;
        let index = self.selected?;
        Some((index, &saved.scan, saved.files.get(index)?))
    }

    /// Forgets the table's pick, so the details panel shows the Space Map's.
    pub(super) fn clear_selection(&mut self) {
        self.selected = None;
    }

    fn select(&mut self, index: usize, cx: &mut Context<Workspace>) {
        self.selected = Some(index);
        self.load_thumbnail(index, cx);
        cx.notify();
    }

    /// The Files card: toolbar, type and age chips, the table and paging.
    /// `rows_height` caps the table's rows so the whole table fits the window once the page
    /// has scrolled to it.
    pub(super) fn files_card(
        &self,
        scope_name: Option<String>,
        rows_height: f32,
        cx: &Context<Workspace>,
    ) -> Div {
        let query = self.input.read(cx).value();
        let title = if query.trim().is_empty() {
            "Files".to_string()
        } else {
            format!("Matches for “{}”", query.trim())
        };
        let shown = self.rows.matches.len();
        let count = match &self.saved {
            Some(saved) if saved.offset > 0 || saved.has_next => format!(
                "{}–{}",
                saved.offset + 1,
                saved.offset + saved.files.len() as u64
            ),
            _ => shown.to_string(),
        };
        let toolbar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .px(px(14.))
            .py(px(12.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(div().text_xs().text_color(color(ui::MUTED)).child(count))
            .when_some(self.saved.as_ref(), |toolbar, saved| {
                let root_name = saved.scan.root.file_name().map_or_else(
                    || saved.scan.root.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let scope = |folder: bool, label: String| {
                    ui::segment(
                        ("file-scope", usize::from(folder)),
                        label,
                        self.folder_scope == folder,
                    )
                    .px(px(10.))
                    .py(px(3.))
                    .text_xs()
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        let results = &mut workspace.results;
                        if results.folder_scope != folder {
                            results.folder_scope = folder;
                            results.load_page(0, false, cx);
                        }
                    }))
                };
                toolbar.child(
                    ui::segments()
                        .ml(px(8.))
                        .child(scope(true, scope_name.unwrap_or_else(|| root_name.clone())))
                        .child(scope(false, format!("All of {root_name}"))),
                )
            })
            .child(div().flex_1())
            .children(
                self.saved
                    .as_ref()
                    .and_then(|saved| saved.export_status.clone())
                    .map(|status| div().text_xs().text_color(color(ui::MUTED)).child(status)),
            )
            .when(self.saved.is_some(), |toolbar| {
                toolbar
                    .child(
                        ui::icon_label_button(
                            "export-csv",
                            IconName::Download,
                            if self.exporting {
                                "Exporting…"
                            } else {
                                "Export CSV"
                            },
                            !self.exporting,
                        )
                        .map(toolbar_size)
                        .on_click(
                            cx.listener(|workspace, _, _, cx| workspace.results.export_csv(cx)),
                        ),
                    )
                    .child(self.columns_button(cx))
            });

        let mut card = ui::card().flex().flex_col().min_w(px(0.)).child(toolbar);
        if let Some(saved) = &self.saved {
            card = card.child(self.chips(saved, cx));
        }
        card.child(self.table(rows_height, cx))
            .children(self.pager(cx))
    }

    /// Selecting a chip swaps the trailing selected state, so the label reads in place.
    fn chips(&self, saved: &SavedResults, cx: &Context<Workspace>) -> Div {
        let mut chips = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .px(px(14.))
            .pb(px(12.));
        match &saved.file_types {
            Some(Ok(totals)) => {
                let all: u64 = totals.iter().map(|total| total.files).sum();
                chips = chips.child(
                    ui::chip(
                        "type-all",
                        "All",
                        Some(all.to_string()),
                        self.file_type.is_none(),
                    )
                    .on_click(cx.listener(|workspace, _, _, cx| {
                        workspace.results.file_type = None;
                        workspace.results.load_page(0, false, cx);
                    })),
                );
                for (position, total) in totals.iter().enumerate() {
                    let file_type = total.file_type;
                    let on = self.file_type == Some(file_type);
                    chips = chips.child(
                        ui::chip(
                            ("type", position),
                            file_type,
                            Some(total.files.to_string()),
                            on,
                        )
                        .on_click(cx.listener(
                            move |workspace, _, _, cx| {
                                workspace.results.file_type = (!on).then_some(file_type);
                                workspace.results.load_page(0, false, cx);
                            },
                        )),
                    );
                }
            }
            Some(Err(error)) => chips = chips.child(error_text(error.clone())),
            None => {}
        }
        chips = chips.child(div().w(px(1.)).h(px(16.)).mx(px(4.)).bg(color(ui::BORDER)));
        for (position, (label, days)) in AGE_OPTIONS.into_iter().enumerate() {
            let on = self.age_days == Some(days);
            chips = chips.child(ui::chip(("age", position), label, None, on).on_click(
                cx.listener(move |workspace, _, _, cx| {
                    workspace.results.age_days = (!on).then_some(days);
                    workspace.results.load_page(0, false, cx);
                }),
            ));
        }
        if saved.scan.duplicate_group_count > 0 {
            let on = saved.duplicates_only;
            chips = chips.child(
                ui::chip("duplicates-only", "Duplicates", None, on).on_click(cx.listener(
                    |workspace, _, _, cx| {
                        if let Some(saved) = &mut workspace.results.saved {
                            saved.duplicates_only = !saved.duplicates_only;
                            workspace.results.load_page(0, false, cx);
                        }
                    },
                )),
            );
        }
        chips
    }

    /// The Columns button and, while open, its popover of checkboxes.
    fn columns_button(&self, cx: &Context<Workspace>) -> Div {
        let button = ui::icon_label_button("file-columns", IconName::Columns3, "Columns", true)
            .map(toolbar_size)
            .on_click(cx.listener(|workspace, _, _, cx| {
                workspace.results.columns_open = !workspace.results.columns_open;
                cx.notify();
            }));
        let popover = self.columns_open.then(|| {
            let mut menu = div()
                .id("file-columns-menu")
                .absolute()
                .right_0()
                .top(px(38.))
                .w(px(220.))
                .p(px(6.))
                .flex()
                .flex_col()
                .rounded(px(12.))
                .border_1()
                .border_color(color(ui::BORDER))
                .bg(color(ui::WHITE))
                .shadow_lg()
                .occlude()
                .on_mouse_down_out(cx.listener(|workspace, _, _, cx| {
                    workspace.results.columns_open = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .text_xs()
                        .text_color(color(ui::MUTED))
                        .child("Show columns"),
                );
            for column in FileColumn::ALL.into_iter().skip(1) {
                let on = self.columns.contains(&column);
                menu = menu.child(
                    menu_row(("file-column", column as usize))
                        .gap(px(10.))
                        .child(ui::checkbox(("file-column-box", column as usize), on).size(px(16.)))
                        .child(column.label())
                        .on_click(cx.listener(move |workspace, _, _, cx| {
                            workspace.toggle_file_column(column, cx);
                        })),
                );
            }
            menu.child(div().h(px(1.)).my(px(4.)).bg(color(ui::BORDER)))
                .child(
                    menu_row("file-columns-reset")
                        .text_color(color(ui::MUTED))
                        .child("Reset to default")
                        .on_click(cx.listener(|workspace, _, _, cx| {
                            workspace.set_file_columns(&FileColumn::DEFAULT, cx);
                        })),
                )
        });
        div().relative().child(button).children(
            popover.map(|menu| deferred(ui::pop_in("file-columns-pop", menu)).with_priority(1)),
        )
    }

    /// The header and virtualized rows. They scroll sideways together when the columns
    /// are wider than the card, and the rows scroll down inside a bounded height.
    fn table(&self, rows_height: f32, cx: &Context<Workspace>) -> AnyElement {
        let columns = self.columns.clone();
        let width: f32 = columns.iter().map(|column| column.width()).sum::<f32>() + ACTIONS_WIDTH;
        let sortable = self.saved.is_some();
        let mut header = div()
            .flex()
            .w_full()
            .h(px(34.))
            .items_center()
            .border_b_1()
            .border_color(color(ui::BORDER))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color(ui::MUTED));
        for column in &columns {
            let column = *column;
            let next = column.next_sort(self.sort).filter(|_| sortable);
            let label = match column.arrow(self.sort).filter(|_| sortable) {
                Some(arrow) => format!("{} {arrow}", column.label()),
                None => column.label().to_string(),
            };
            let cell = column_cell(column)
                .id(("file-header", column as usize))
                .child(label)
                .when_some(next, |cell, sort| {
                    cell.cursor_pointer()
                        .hover(|cell| cell.text_color(color(ui::INK)))
                        .on_click(cx.listener(move |workspace, _, _, cx| {
                            workspace.results.sort = sort;
                            workspace.results.load_page(0, false, cx);
                        }))
                });
            header = header.child(cell);
        }
        header = header.child(div().w(px(ACTIONS_WIDTH)).flex_none());

        let rows = self.rows.matches.len();
        let body = if let Some(message) = self.status_line() {
            message.into_any_element()
        } else if rows == 0 {
            div()
                .p(px(28.))
                .text_center()
                .text_size(px(13.))
                .text_color(color(ui::MUTED))
                .child("No files match")
                .into_any_element()
        } else {
            uniform_list(
                "file-rows",
                rows,
                cx.processor(|workspace, range: Range<usize>, _, cx| {
                    workspace.results.render_rows(range, cx)
                }),
            )
            .track_scroll(&self.list)
            .w_full()
            .h(px((rows as f32 * ROW_HEIGHT).min(
                rows_height.max(VISIBLE_ROWS as f32 * ROW_HEIGHT / 2.),
            )))
            .into_any_element()
        };
        // Scrolling the rows notifies this view, so the button follows the scroll position.
        let scrolled = rows > 0 && self.list.0.borrow().base_handle.offset().y < px(-1.);
        let to_top = scrolled.then(|| {
            ui::with_tooltip(
                div()
                    .id("files-to-top")
                    .absolute()
                    .right(px(16.))
                    .bottom(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(36.))
                    .rounded_full()
                    .bg(color(ui::WHITE))
                    .border_1()
                    // No shadow: the table clips it at the edge.
                    .border_color(color(ui::CONTROL_BORDER))
                    .text_color(color(ui::INK))
                    .cursor_pointer()
                    .hover(|button| button.bg(color(ui::SURFACE)))
                    .child(Icon::new(IconName::ArrowUp).small()),
                "Back to top",
            )
            .on_click(cx.listener(|workspace, _, _, cx| {
                workspace
                    .results
                    .list
                    .scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }))
        });
        // Wheel over the table moves the page until the table reaches the top of the window,
        // then the rows; back up, the rows return to their top before the page moves.
        let page = self.page.clone();
        let list = self.list.0.borrow().base_handle.clone();
        let sideways = self.sideways.clone();
        let chain = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    // `should_handle_scroll`, not `is_hovered`: the rows on top let wheel events
                    // through but hide this canvas from hover. Dialogs still block it.
                    if phase != DispatchPhase::Capture || !hitbox.should_handle_scroll(window) {
                        return;
                    }
                    let delta = event.delta.pixel_delta(window.line_height());
                    // Sideways moves the columns: a tilt wheel or trackpad swipe, or Shift with
                    // a plain wheel (Windows sends that sideways already; elsewhere it may not).
                    let dx = if event.modifiers.shift && delta.x == px(0.) {
                        delta.y
                    } else if delta.x.abs() > delta.y.abs() {
                        delta.x
                    } else {
                        px(0.)
                    };
                    if dx != px(0.) {
                        if scroll_sideways(&sideways, dx) {
                            window.refresh();
                        }
                        // Otherwise the page would take it as an up-or-down scroll.
                        cx.stop_propagation();
                        return;
                    }
                    if chain_scroll(&page, &list, delta.y) {
                        window.refresh();
                    }
                    cx.stop_propagation();
                });
            },
        )
        .absolute()
        .inset_0();
        div()
            .relative()
            .w_full()
            .child(chain)
            .child(
                div()
                    .id("file-table")
                    .w_full()
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.sideways)
                    // Room for the scrollbar, so it never covers the last row.
                    .pb(px(SCROLLBAR_SPACE))
                    .border_t_1()
                    .border_color(color(ui::BORDER))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .min_w(px(width))
                            .child(header)
                            .child(body),
                    ),
            )
            .children(to_top)
            // Always shown, so columns past the window's edge can be reached with a mouse:
            // drag it, or use Shift with the wheel.
            .child(Scrollbar::horizontal(&self.sideways).mode(ScrollbarMode::Always))
            .into_any_element()
    }

    /// Loading or a load error in place of the rows.
    fn status_line(&self) -> Option<Div> {
        let saved = self.saved.as_ref()?;
        if let Some(error) = &saved.error {
            return Some(div().p(px(28.)).child(error_text(error.clone())));
        }
        // Rows already shown stay while a reload runs, so only an empty table says so.
        (saved.loading && self.rows.matches.is_empty()).then(|| {
            div()
                .p(px(28.))
                .text_center()
                .text_size(px(13.))
                .text_color(color(ui::MUTED))
                .child("Loading files…")
        })
    }

    fn render_rows(&self, range: Range<usize>, cx: &Context<Workspace>) -> Vec<AnyElement> {
        range
            .filter_map(|visible| self.rows.matches.get(visible).copied())
            .map(|source| self.render_row(source, cx))
            .collect()
    }

    fn render_row(&self, source: usize, cx: &Context<Workspace>) -> AnyElement {
        let file = &self.rows.files[source];
        let saved = self.saved.is_some();
        let mut row = div()
            .id(("file-row", source))
            .flex()
            .w_full()
            .h(px(ROW_HEIGHT))
            .items_center()
            .border_b_1()
            .border_color(color(ui::ROW_LINE))
            .text_size(px(13.))
            .map(|row| {
                if self.selected == Some(source) {
                    row.bg(color(ui::SELECTED))
                } else {
                    row.hover(|row| row.bg(color(ui::SUBTLE)))
                }
            });
        if saved {
            // One click shows the file in the details panel; a double click opens the dialog
            // with its full evidence.
            row = row.cursor_pointer().on_click(cx.listener(
                move |workspace, event: &ClickEvent, _, cx| {
                    if event.click_count() >= 2 {
                        workspace.file_action(RowAction::Inspect, source, cx);
                    } else {
                        workspace.results.select(source, cx);
                    }
                },
            ));
        }
        for column in &self.columns {
            let cell = column_cell(*column);
            row = row.child(match column {
                FileColumn::Name => cell
                    .gap(px(10.))
                    .child(img(file.icon).size(px(16.)).flex_none())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(file.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(ui::PATH_FONT)
                                    .text_size(px(11.))
                                    .text_color(color(ui::MUTED))
                                    .child(file.folder.clone()),
                            ),
                    ),
                FileColumn::Share => cell
                    .gap(px(8.))
                    .child(ui::rainbow_meter(file.share, 6.))
                    .child(
                        div()
                            .w(px(44.))
                            .flex_none()
                            .text_right()
                            .text_xs()
                            .text_color(color(ui::MUTED))
                            .child(share_label(file.share)),
                    ),
                FileColumn::Size => cell.whitespace_nowrap().child(file.size.clone()),
                _ => cell
                    .text_color(color(ui::MUTED))
                    .child(div().truncate().child(self.rows.cell_text(source, *column))),
            });
        }
        let trash = saved.then(|| {
            ui::with_tooltip(
                ui::row_icon_button(("file-row-trash", source), IconName::Trash),
                "Move to Trash…",
            )
            .on_click(cx.listener(move |workspace, _, _, cx| {
                // Keep the click from also picking the row underneath.
                cx.stop_propagation();
                workspace.file_action(RowAction::Trash, source, cx);
            }))
        });
        row.child(
            div()
                .w(px(ACTIONS_WIDTH))
                .flex_none()
                .flex()
                .justify_center()
                .children(trash),
        )
        .into_any_element()
    }

    /// Load more under the table when the matches run past what is shown. The next page is
    /// appended, so the table and the page stay where they are.
    fn pager(&self, cx: &Context<Workspace>) -> Option<Div> {
        let saved = self.saved.as_ref().filter(|saved| saved.has_next)?;
        let label = if saved.loading {
            "Loading…".to_string()
        } else {
            format!("Show {PAGE_SIZE} more")
        };
        let button = ui::button("more-files", label, Variant::Ghost, !saved.loading, true);
        let button = if saved.loading {
            button
        } else {
            button.on_click(cx.listener(|workspace, _, _, cx| workspace.results.load_more(cx)))
        };
        Some(
            div()
                .flex()
                .justify_center()
                .px(px(14.))
                .py(px(10.))
                .border_t_1()
                .border_color(color(ui::BORDER))
                .child(button),
        )
    }

    /// The saved file at `index` and its scan, for Move to Trash.
    fn saved_file(&self, index: usize) -> Option<(SavedScan, PathBuf)> {
        let saved = self.saved.as_ref()?;
        Some((saved.scan.clone(), saved.files.get(index)?.path.clone()))
    }

    pub(super) fn thumbnail_of(&self, path: &Path) -> Option<Arc<Image>> {
        self.thumbnail
            .as_ref()
            .filter(|(shown, _)| shown == path)
            .map(|(_, image)| Arc::clone(image))
    }

    /// Makes a bounded thumbnail of the saved file at `index` in the background, when it is
    /// an image the scanner can decode.
    fn load_thumbnail(&mut self, index: usize, cx: &mut Context<Workspace>) {
        let Some(file) = self.saved.as_ref().and_then(|saved| saved.files.get(index)) else {
            return;
        };
        if self
            .thumbnail
            .as_ref()
            .is_some_and(|(path, _)| *path == file.path)
        {
            return;
        }
        self.thumbnail = None;
        self.thumbnail_request = None;
        if !is_hashable_image(&file.path) {
            return;
        }
        let file = file.clone();
        self.thumbnail_request = Some(cx.spawn(async move |workspace, cx| {
            let path = file.path.clone();
            let png = cx
                .background_spawn(async move { image_preview(&file, &AtomicBool::new(false)) })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                match png {
                    Ok(png) => {
                        let image = Arc::new(Image::from_bytes(ImageFormat::Png, png));
                        workspace.results.thumbnail = Some((path, image));
                    }
                    Err(error) => log::info!("No thumbnail for {}: {error}", path.display()),
                }
                cx.notify();
            });
        }));
    }

    /// The details dialog for a file double-clicked in the table, or nothing.
    pub(super) fn detail_modal(&self, cx: &Context<Workspace>) -> Option<AnyElement> {
        let index = self.detail?;
        let saved = self.saved.as_ref()?;
        let file = saved.files.get(index)?;
        let footer = div()
            .flex()
            .gap(px(8.))
            .child(
                ui::button("file-detail-done", "Close", Variant::Ghost, true, true).on_click(
                    cx.listener(|workspace, _, _, cx| {
                        workspace.results.detail = None;
                        cx.notify();
                    }),
                ),
            )
            .child(
                ui::button(
                    "file-detail-trash",
                    "Move to Trash…",
                    Variant::Primary,
                    true,
                    true,
                )
                .on_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.file_action(RowAction::Trash, index, cx)
                })),
            );
        let close =
            ui::close_button("file-detail-close").on_click(cx.listener(|workspace, _, _, cx| {
                workspace.results.detail = None;
                cx.notify();
            }));
        Some(ui::modal(
            "file-detail",
            "File details",
            480.,
            inspector::scanned_file(
                file,
                saved.scan.large_file_threshold,
                saved.evidence.get(&file.path),
                saved.scan.started_at().ok(),
                ("file-detail-open", self.thumbnail_of(&file.path)),
            ),
            Some(footer.into_any_element()),
            close,
        ))
    }
}

impl Workspace {
    /// A Files row action: show the file's details dialog, or start Move to Trash.
    pub(super) fn file_action(&mut self, action: RowAction, index: usize, cx: &mut Context<Self>) {
        match action {
            RowAction::Inspect => {
                self.results.detail = Some(index);
                self.results.selected = Some(index);
                self.results.load_thumbnail(index, cx);
            }
            RowAction::Trash => {
                self.results.detail = None;
                if let Some((scan, path)) = self.results.saved_file(index) {
                    self.ask_trash(scan, path, cx);
                }
            }
        }
        cx.notify();
    }
}

/// A table cell at its column's width; Name also takes the spare room.
fn column_cell(column: FileColumn) -> Div {
    let cell = div()
        .flex()
        .items_center()
        .min_w(px(0.))
        .px(px(CELL_PADDING));
    let cell = match column {
        FileColumn::Name => cell.flex_1().min_w(px(column.width())),
        _ => cell.w(px(column.width())).flex_none(),
    };
    if column == FileColumn::Size {
        cell.justify_end()
    } else {
        cell
    }
}

/// Height kept free under the table for its horizontal scrollbar.
const SCROLLBAR_SPACE: f32 = 12.;

/// Moves the table's columns by `dx` (negative shows columns further right). Returns
/// whether they moved.
fn scroll_sideways(columns: &ScrollHandle, dx: Pixels) -> bool {
    let offset = columns.offset();
    let x = (offset.x + dx).clamp((-columns.max_offset().x).min(px(0.)), px(0.));
    if x != offset.x {
        columns.set_offset(point(x, offset.y));
    }
    x != offset.x
}

/// Moves `dy` (negative scrolls down) through the page and the rows in order: down, the page
/// first until it can go no further, then the rows; up, the rows first back to their top,
/// then the page. Returns whether anything moved.
fn chain_scroll(page: &ScrollHandle, rows: &ScrollHandle, dy: Pixels) -> bool {
    let move_by = |handle: &ScrollHandle, dy: Pixels| -> Pixels {
        let offset = handle.offset();
        let lowest = -handle.max_offset().y;
        let y = (offset.y + dy).clamp(lowest.min(px(0.)), px(0.));
        if y != offset.y {
            handle.set_offset(point(offset.x, y));
        }
        y - offset.y
    };
    let (first, second) = if dy < px(0.) {
        (page, rows)
    } else {
        (rows, page)
    };
    let moved = move_by(first, dy);
    let moved_too = move_by(second, dy - moved);
    moved != px(0.) || moved_too != px(0.)
}

/// A toolbar button at the scope tabs' height and the title's text size, so it sits in
/// line with them instead of towering over them.
fn toolbar_size(button: gpui_kit::Stateful<Div>) -> gpui_kit::Stateful<Div> {
    button.h(px(28.)).py_0().px(px(10.)).gap(px(6.)).text_xs()
}

pub(super) fn menu_row(id: impl Into<gpui_kit::ElementId>) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .px(px(8.))
        .py(px(7.))
        .rounded(px(8.))
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|row| row.bg(color(ui::SUBTLE)))
}

/// A short error line in the design's red.
pub(super) fn error_text(text: impl Into<gpui_kit::SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(color(0xb42318))
        .child(text.into())
}

fn age_cutoff(scan: &SavedScan, days: Option<u64>) -> io::Result<Option<SystemTime>> {
    let Some(days) = days else { return Ok(None) };
    let seconds = days.checked_mul(24 * 60 * 60).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Age filter duration is too large",
        )
    })?;
    scan.started_at()?
        .checked_sub(Duration::from_secs(seconds))
        .map(Some)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Age filter date is outside the supported range",
            )
        })
}

/// The scan's counts, for the capacity header's ⓘ.
pub(super) fn summary_line(
    progress: ScanProgress,
    cancelled: bool,
    large_file_count: u64,
) -> String {
    let status = if cancelled { "Cancelled scan · " } else { "" };
    format!(
        "{status}{} files · {} logical size · {} large · {} skipped · {} errors",
        progress.files,
        format_bytes(progress.logical_bytes),
        large_file_count,
        progress.skipped,
        progress.errors
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use scan_engine::{FileRecord, ScanSummary};
    use scan_store::{FileFilter, ScanStore};

    #[test]
    fn age_filter_uses_saved_time_and_preserves_pre_epoch_boundaries()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = tempfile::tempdir()?;
        let mut store = ScanStore::open(&fixture.path().join("scans.sqlite3"))?;
        let mut writer = store.begin_scan(fixture.path(), 100)?;
        let cutoff =
            SystemTime::UNIX_EPOCH - Duration::from_millis(1) - Duration::from_secs(30 * 86400);
        // Windows clocks tick every 100 ns, so smaller steps would round to the same time.
        for (name, modified) in [
            ("older", cutoff - Duration::from_nanos(100)),
            ("boundary", cutoff),
            ("newer", cutoff + Duration::from_nanos(100)),
        ] {
            writer.insert_file(&FileRecord {
                path: fixture.path().join(name),
                logical_bytes: 1,
                created: None,
                modified: Some(modified),
                read_only: false,
            })?;
        }
        let mut scan = writer.finish(&ScanSummary::default(), 0)?;
        scan.started_unix_ms = -1;
        assert_eq!(age_cutoff(&scan, Some(30))?, Some(cutoff));
        let filter = FileFilter {
            modified_before: age_cutoff(&scan, Some(30))?,
            ..Default::default()
        };
        let matches = store.filtered_files(scan.id, &filter, 10, 0)?;
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].path.file_name().unwrap(), "older");
        assert_eq!(age_cutoff(&scan, None)?, None);
        assert!(age_cutoff(&scan, Some(u64::MAX)).is_err());
        Ok(())
    }
}
