//! Space Map: a saved scan's folders by size, as a WizTree-style list and a treemap.

use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, Entity, Hsla, InteractiveElement as _,
    IntoElement, MouseMoveEvent, ParentElement as _, Stateful, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div, img, px, relative, uniform_list,
};
use scan_engine::{VolumeSpace, volume_space};
use scan_store::{FolderEntry, FolderSummary, SavedScan, SpaceNode};

use super::theme::{on_type_color, type_color};
use super::{Workspace, open_file, scan::format_bytes, storage};

mod deep;

/// One size-list row. Rows share a height so the list can virtualize: a folder can hold
/// tens of thousands of direct entries, and only the visible ones are laid out.
const ROW_HEIGHT: f32 = 30.0;
/// The size list never shrinks below this; the page scrolls instead.
const MIN_LIST_HEIGHT: f32 = 320.0;
/// Treemap blocks for one folder; smaller entries fold into the list only.
const MAX_BLOCKS: usize = 60;
const TREEMAP_WIDTH: f32 = 440.0;
/// The page treemap's element id; the footer's mini-map has its own.
const MAP_ID: &str = "space-map-block";
const TREEMAP_HEIGHT: f32 = 320.0;
/// The deep treemap's size floor: entries under this share of the folder fold into their
/// parent. At 1/50,000 a kept entry still covers about 10 px² of a 700 × 700 map.
const TREE_DETAIL: u64 = 50_000;

#[derive(Default)]
pub(super) struct SpaceMap {
    scan: Option<SavedScan>,
    pub(super) folder: PathBuf,
    pub(super) summary: Option<FolderSummary>,
    /// Position in `summary.entries` shown in the inspector.
    selected: Option<usize>,
    loading: bool,
    error: Option<String>,
    request: Option<Task<()>>,
    /// Logical bytes by last-modified year for the whole scan, for the Amber Deck footer.
    pub(super) years: Vec<(i32, u64)>,
    years_request: Option<Task<()>>,
    /// The scan volume's capacity and free space, for the footer's disk meter.
    disk: Option<VolumeSpace>,
    /// Everything beneath `folder` for the deep treemap; until it loads, the map shows
    /// `summary`'s top level.
    tree: Option<Rc<SpaceNode>>,
    tree_request: Option<Task<()>>,
    layouts: deep::LayoutCache,
    /// The deep treemap box under the mouse, by map id and tile.
    hovered: Option<(&'static str, u32)>,
    /// Name search: filters the size list and lights up matching treemap boxes at every
    /// depth. It stays while you open folders.
    search: Option<Entity<InputState>>,
    /// The search text, lowercase and trimmed.
    query: String,
    _search_changes: Option<Subscription>,
}

impl SpaceMap {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find by name"));
        let changes = cx.subscribe(&search, |workspace, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                workspace.space_map.query = input.read(cx).value().trim().to_lowercase();
                cx.notify();
            }
        });
        Self {
            search: Some(search),
            _search_changes: Some(changes),
            ..Self::default()
        }
    }

    /// Searches as if `query` were typed, for the UI smoke run.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn search_for(&mut self, query: &str) {
        self.query = query.to_lowercase();
    }

    fn matches(&self, entry: &FolderEntry) -> bool {
        self.query.is_empty()
            || entry
                .name
                .to_string_lossy()
                .to_lowercase()
                .contains(&self.query)
    }

    /// Shows `scan` from its root, or keeps the current folder when it is already open.
    pub(super) fn open(&mut self, scan: Option<SavedScan>, cx: &mut Context<Workspace>) {
        let same_scan = self.scan.as_ref().map(|scan| scan.id) == scan.as_ref().map(|scan| scan.id);
        self.scan = scan;
        if !same_scan {
            self.load_years(cx);
        }
        match &self.scan {
            Some(scan) if !same_scan || self.summary.is_none() => {
                let root = scan.root.clone();
                self.open_folder(root, cx);
            }
            Some(_) => {}
            None => {
                self.request = None;
                self.summary = None;
                self.loading = false;
                cx.notify();
            }
        }
    }

    /// The id of the scan being shown, so another layout can tell when to reopen it.
    pub(super) fn scan_id(&self) -> Option<i64> {
        self.scan.as_ref().map(|scan| scan.id)
    }

    /// Loads the footer's whole-scan data: size by year and the volume's free space.
    fn load_years(&mut self, cx: &mut Context<Workspace>) {
        self.years.clear();
        self.disk = None;
        let Some(scan) = &self.scan else {
            self.years_request = None;
            return;
        };
        let scan_id = scan.id;
        let root = scan.root.clone();
        self.years_request = Some(cx.spawn(async move |workspace, cx| {
            let (years, disk) = cx
                .background_spawn(async move {
                    let years = storage::open()
                        .and_then(|store| store.modified_years(scan_id).map_err(io::Error::other));
                    (years, volume_space(&root).ok())
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                if workspace.space_map.scan_id() != Some(scan_id) {
                    return;
                }
                workspace.space_map.disk = disk;
                match years {
                    Ok(years) => workspace.space_map.years = years,
                    Err(error) => log::warn!("Could not total modified years: {error}"),
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Workspace>) {
        let Some(scan) = &self.scan else {
            return;
        };
        let scan_id = scan.id;
        self.folder = folder.clone();
        self.summary = None;
        self.tree = None;
        self.tree_request = None;
        self.hovered = None;
        self.selected = None;
        self.error = None;
        self.loading = true;
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let target = folder.clone();
            let result = cx
                .background_spawn(async move {
                    storage::open()?
                        .folder_summary(scan_id, &target)
                        .map_err(io::Error::other)
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let map = &mut workspace.space_map;
                if map.folder != folder {
                    return;
                }
                map.loading = false;
                match result {
                    Ok(summary) => {
                        map.summary = Some(summary);
                        map.load_tree(cx);
                    }
                    Err(error) => map.error = Some(format!("Could not total folders: {error}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Loads everything beneath the folder for the deep treemap, in the background.
    fn load_tree(&mut self, cx: &mut Context<Workspace>) {
        let (Some(scan_id), Some(summary)) = (self.scan_id(), &self.summary) else {
            return;
        };
        let folder = self.folder.clone();
        let min_bytes = summary.logical_bytes / TREE_DETAIL;
        self.tree_request = Some(cx.spawn(async move |workspace, cx| {
            let target = folder.clone();
            let tree = cx
                .background_spawn(async move {
                    storage::open()?
                        .space_tree(scan_id, &target, min_bytes)
                        .map_err(io::Error::other)
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let map = &mut workspace.space_map;
                if map.folder != folder {
                    return;
                }
                match tree {
                    Ok(tree) => map.tree = Some(Rc::new(tree)),
                    Err(error) => log::warn!("Could not load the folder tree: {error}"),
                }
                cx.notify();
            });
        }));
    }

    /// A click in the deep treemap: a top-level file shows in the inspector; anything else
    /// opens the deepest folder holding it.
    fn open_hit(&mut self, hit: deep::Hit, cx: &mut Context<Workspace>) {
        let folder = if hit.is_folder {
            hit.path.as_path()
        } else {
            hit.path.parent().unwrap_or(Path::new(""))
        };
        if !folder.as_os_str().is_empty() {
            let folder = self.folder.join(folder);
            self.open_folder(folder, cx);
            return;
        }
        let index = self.summary.as_ref().and_then(|summary| {
            summary
                .entries
                .iter()
                .position(|entry| entry.name == hit.path.as_os_str())
        });
        if let Some(index) = index.filter(|_| !hit.small_entries) {
            self.selected = Some(index);
            cx.notify();
        }
    }

    /// Opens a folder entry, or shows a file entry in the inspector.
    pub(super) fn choose(&mut self, index: usize, cx: &mut Context<Workspace>) {
        let Some(entry) = self
            .summary
            .as_ref()
            .and_then(|summary| summary.entries.get(index))
        else {
            return;
        };
        if entry.is_folder {
            let folder = self.folder.join(&entry.name);
            self.open_folder(folder, cx);
        } else {
            self.selected = Some(index);
            cx.notify();
        }
    }

    /// The whole page: size list beside the treemap and inspector.
    pub(super) fn render(&self, cx: &Context<Workspace>) -> Stateful<Div> {
        let (page, loaded) = self.frame(cx);
        let Some((scan, summary)) = loaded else {
            return page;
        };
        // The list and the treemap column each scroll inside the row; the page scrolls when
        // the window is too short for the row's minimum height.
        page.child(
            div()
                .flex()
                .gap_4()
                .flex_1()
                .min_h(px(MIN_LIST_HEIGHT))
                .child(self.size_list(summary, cx))
                .child(
                    div()
                        .id("space-map-side")
                        .flex()
                        .flex_none()
                        .overflow_y_scroll()
                        .flex_col()
                        .gap_3()
                        .w(px(TREEMAP_WIDTH))
                        .child(self.treemap(
                            MAP_ID,
                            summary,
                            TREEMAP_WIDTH,
                            Some(TREEMAP_HEIGHT),
                            cx,
                        ))
                        .child(self.inspector(scan, summary, cx)),
                ),
        )
    }

    /// Treemap and inspector only, for Amber Deck's left panel.
    pub(super) fn render_map(&self, cx: &Context<Workspace>) -> Stateful<Div> {
        let (page, loaded) = self.frame(cx);
        let Some((scan, summary)) = loaded else {
            return page;
        };
        page.child(self.treemap(MAP_ID, summary, TREEMAP_WIDTH, Some(TREEMAP_HEIGHT), cx))
            .child(self.inspector(scan, summary, cx))
    }

    /// The size list only, for Amber Deck's right panel.
    pub(super) fn render_tree(&self, cx: &Context<Workspace>) -> Stateful<Div> {
        let (page, loaded) = self.frame(cx);
        let Some((_, summary)) = loaded else {
            return page;
        };
        page.child(self.size_list(summary, cx))
    }

    /// Amber Deck's footer, after the design: a transport row (logical size up to and after
    /// the selection, the cleanup queue, disk use), graphs that grow and shrink with the
    /// footer when its divider is dragged, and a caption naming the selection.
    pub(super) fn footer(&self, queue: (usize, u64), cx: &Context<Workspace>) -> Div {
        let theme = cx.theme();
        let summary = self
            .summary
            .as_ref()
            .filter(|summary| !summary.entries.is_empty());
        let caption = match (summary, self.selected) {
            (Some(summary), Some(index)) => {
                let entry = &summary.entries[index];
                format!(
                    "{} · {} · {} files",
                    self.folder.join(&entry.name).display(),
                    format_bytes(entry.logical_bytes),
                    entry.files
                )
            }
            (Some(summary), None) => format!(
                "{} · {} · {} files",
                self.folder.display(),
                format_bytes(summary.logical_bytes),
                summary.files
            ),
            _ if self.scan.is_none() => "No scan open. Choose a folder to scan.".into(),
            _ => "Totalling folders…".into(),
        };
        let label = |text: &'static str| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .text_ellipsis()
                .child(text)
        };
        let separator = || div().w(px(1.0)).h(px(20.0)).bg(theme.border);

        // Transport. With a file selected: this folder's entries played largest first up to
        // it. Otherwise: how much of the whole scan the open folder holds.
        let (played, total) = match (summary, self.selected) {
            (Some(summary), Some(index)) => (
                summary.entries[..=index]
                    .iter()
                    .map(|entry| entry.logical_bytes)
                    .sum(),
                summary.logical_bytes,
            ),
            (Some(summary), None) => (
                summary.logical_bytes,
                self.scan
                    .as_ref()
                    .map_or(summary.logical_bytes, |scan| scan.progress.logical_bytes),
            ),
            _ => (0, 0),
        };
        let position = fraction(played, total);
        let progress = div()
            .relative()
            .flex_1()
            .min_w(px(120.0))
            .h(px(6.0))
            .rounded(px(3.0))
            .bg(theme.border)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .h_full()
                    .w(relative(position))
                    .bg(theme.primary),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-4.0))
                    .left(relative(position))
                    .w(px(2.0))
                    .h(px(14.0))
                    .bg(theme.foreground),
            );
        let disk = self.disk.map(|disk| {
            let used = 1.0 - fraction(disk.available_bytes, disk.capacity_bytes);
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Icon::new(IconName::HardDrive).small())
                .child(
                    div()
                        .w(px(90.0))
                        .h(px(4.0))
                        .bg(theme.muted)
                        .child(div().h_full().w(relative(used)).bg(theme.primary)),
                )
                .child(format!(
                    "{:.0}% used · {} free",
                    used * 100.0,
                    format_bytes(disk.available_bytes)
                ))
        });
        let transport = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .text_xs()
            .child(div().w(px(76.0)).child(format_bytes(played)))
            .child(progress)
            .child(
                div()
                    .w(px(76.0))
                    .text_right()
                    .child(match total.saturating_sub(played) {
                        0 => format_bytes(0),
                        left => format!("-{}", format_bytes(left)),
                    }),
            )
            .child(separator())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_semibold()
                    .text_color(theme.primary)
                    .child(Icon::new(IconName::Inbox).small())
                    .child(format!(
                        "Queue · {} · {}",
                        super::scan::count(queue.0 as u64, "item"),
                        format_bytes(queue.1)
                    )),
            )
            .children(disk.map(|disk| {
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(separator())
                    .child(disk)
            }));

        // Size by last-modified year: bar heights are fractions of the graph area.
        let largest_year = self
            .years
            .iter()
            .map(|(_, bytes)| *bytes)
            .max()
            .unwrap_or(1);
        let shown_years = active_years(&self.years);
        let mut year_bars = div().flex().items_end().gap_1().flex_1().min_h(px(0.0));
        let mut year_labels = div().flex().gap_1();
        for (year, bytes) in &shown_years {
            year_bars = year_bars.child(
                div()
                    .flex_1()
                    .max_w(px(44.0))
                    .h(relative(fraction(*bytes, largest_year).max(0.03)))
                    .bg(theme.primary),
            );
            year_labels = year_labels.child(
                div()
                    .flex_1()
                    .max_w(px(44.0))
                    .text_xs()
                    .text_center()
                    .text_color(theme.muted_foreground)
                    .child(year.to_string()),
            );
        }

        // File types in this folder.
        let mut types = div()
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden();
        if let Some(summary) = summary {
            let largest = summary.types.first().map_or(1, |total| total.logical_bytes);
            for total in summary.types.iter().take(6) {
                types = types.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .size(px(8.0))
                                .flex_none()
                                .bg(type_color(total.file_type)),
                        )
                        .child(div().w(px(96.0)).text_ellipsis().child(total.file_type))
                        .child(
                            div().flex_1().h(px(6.0)).bg(theme.muted).child(
                                div()
                                    .h_full()
                                    .w(relative(fraction(total.logical_bytes, largest)))
                                    .bg(type_color(total.file_type)),
                            ),
                        )
                        .child(
                            div()
                                .w(px(64.0))
                                .text_right()
                                .text_color(theme.muted_foreground)
                                .child(format_bytes(total.logical_bytes)),
                        ),
                );
            }
        }

        // The design's waveform: entries by size, centred, played up to the selection.
        let mut wave = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .flex_1()
            .min_h(px(0.0));
        if let Some(summary) = summary {
            let largest = summary.entries[0].logical_bytes.max(1);
            for (index, entry) in summary.entries.iter().take(MAX_BLOCKS).enumerate() {
                let played = self.selected.is_some_and(|selected| index <= selected);
                wave = wave.child(
                    div()
                        .id(("space-map-strip", index))
                        .flex_1()
                        .min_w(px(3.0))
                        .h(relative(fraction(entry.logical_bytes, largest).max(0.06)))
                        .rounded(px(1.0))
                        .bg(if self.selected == Some(index) {
                            theme.foreground
                        } else {
                            theme.primary
                        })
                        .opacity(if played || self.selected.is_none() {
                            1.0
                        } else {
                            0.4
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(move |workspace, _, _, cx| {
                            workspace.space_map.choose(index, cx);
                        })),
                );
            }
        }

        let column = |width: Option<f32>| {
            let column = div()
                .flex()
                .flex_col()
                .gap_1()
                .min_h(px(0.0))
                .min_w(px(0.0));
            match width {
                Some(width) => column.w(px(width)).flex_shrink_0(),
                None => column.flex_1(),
            }
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.title_bar)
            .child(transport)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.0))
                    .gap_4()
                    .px_3()
                    .py_2()
                    .child(
                        column(Some(250.0))
                            .child(label("Size by last-modified year (UTC)"))
                            .child(year_bars)
                            .child(year_labels),
                    )
                    .child(
                        column(Some(240.0))
                            .child(label("Types in this folder"))
                            .child(types),
                    )
                    .child(
                        column(None)
                            .child(label(
                                "Entries by size · played up to the selection · click to open",
                            ))
                            .child(wave),
                    )
                    .when_some(summary, |row, summary| {
                        row.child(
                            div()
                                .w(px(170.0))
                                .h_full()
                                .flex_shrink_0()
                                .border_2()
                                .border_color(theme.primary)
                                .child(self.treemap(
                                    "space-map-mini-block",
                                    summary,
                                    170.0,
                                    None,
                                    cx,
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(theme.border)
                    .text_sm()
                    .text_center()
                    .line_clamp(1)
                    .child(caption),
            )
    }

    /// The header, breadcrumbs and loading state every Space Map view shares, plus the scan
    /// and folder totals once they are loaded and non-empty.
    fn frame(
        &self,
        cx: &Context<Workspace>,
    ) -> (Stateful<Div>, Option<(&SavedScan, &FolderSummary)>) {
        let muted = cx.theme().muted_foreground;
        let at_root = self
            .scan
            .as_ref()
            .is_none_or(|scan| self.folder == scan.root);
        // The page scrolls, so the inspector and controls stay reachable in a short window.
        let page = div()
            .id("space-map-page")
            .flex()
            .flex_col()
            .size_full()
            .gap_3()
            .p_6()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_xl().font_semibold().child("Space Map"))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("space-map-up")
                                    .small()
                                    .label("Up one folder")
                                    .disabled(self.loading || at_root)
                                    .on_click(cx.listener(|workspace, _, _, cx| {
                                        let map = &mut workspace.space_map;
                                        if let Some(parent) = map.folder.parent() {
                                            let parent = parent.to_path_buf();
                                            map.open_folder(parent, cx);
                                        }
                                    })),
                            )
                            .child(
                                Button::new("space-map-refresh")
                                    .small()
                                    .label("Refresh")
                                    .disabled(self.loading || self.scan.is_none())
                                    .on_click(cx.listener(|workspace, _, _, cx| {
                                        let folder = workspace.space_map.folder.clone();
                                        workspace.space_map.open_folder(folder, cx);
                                    })),
                            ),
                    ),
            );
        let Some(scan) = &self.scan else {
            let hint = div().text_sm().text_color(muted).child(
                "Run a scan, or open one from Scan History, to see which folders use the most space.",
            );
            return (page.child(hint), None);
        };

        let page = page
            .child(self.breadcrumbs(scan, cx))
            .children(self.search_row(cx))
            .child(div().text_sm().text_color(muted).child(
                "Logical sizes from the saved scan, not a live view. Nothing here moves files: \
                 use Review and Cleanup Queue for that.",
            ));
        let status = |text: String, color| div().text_sm().text_color(color).child(text);
        if self.loading {
            return (page.child(status("Totalling folders…".into(), muted)), None);
        }
        if let Some(error) = &self.error {
            return (page.child(status(error.clone(), cx.theme().danger)), None);
        }
        match &self.summary {
            Some(summary) if !summary.entries.is_empty() => (page, Some((scan, summary))),
            Some(_) => (
                page.child(status("No indexed files in this folder.".into(), muted)),
                None,
            ),
            None => (page, None),
        }
    }

    /// The name search and, while searching, how many entries match here and in the map.
    fn search_row(&self, cx: &Context<Workspace>) -> Option<Div> {
        let search = self.search.as_ref()?;
        let muted = cx.theme().muted_foreground;
        let status = self
            .summary
            .as_ref()
            .filter(|_| !self.query.is_empty())
            .map(|summary| {
                let here = summary
                    .entries
                    .iter()
                    .filter(|entry| self.matches(entry))
                    .count();
                let mut text = format!("{here} in this folder");
                if let Some(boxes) = deep::match_count(&self.layouts, MAP_ID, &self.query) {
                    let plural = if boxes == 1 { "" } else { "es" };
                    text.push_str(&format!(" · {boxes} box{plural} in the map"));
                }
                text
            });
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div().w(px(260.0)).child(
                        Input::new(search)
                            .small()
                            .cleanable(true)
                            .aria_label("Find by name in the Space Map"),
                    ),
                )
                .children(status.map(|status| div().text_sm().text_color(muted).child(status))),
        )
    }

    /// Drill-down path: the scan root, then each folder below it, separated by `›`.
    /// The full path wraps underneath so long names stay readable.
    fn breadcrumbs(&self, scan: &SavedScan, cx: &Context<Workspace>) -> Div {
        let theme = cx.theme();
        let mut folders: Vec<&Path> = self
            .folder
            .ancestors()
            .take_while(|folder| folder.starts_with(&scan.root))
            .collect();
        folders.reverse();
        let last = folders.len().saturating_sub(1);
        let mut crumbs = div().flex().flex_wrap().items_center().gap_1();
        for (position, folder) in folders.into_iter().enumerate() {
            let label = folder.file_name().map_or_else(
                || folder.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            let icon = if position == 0 {
                IconName::HardDrive
            } else {
                IconName::Folder
            };
            if position > 0 {
                crumbs = crumbs.child(
                    Icon::new(IconName::ChevronRight)
                        .small()
                        .text_color(theme.muted_foreground),
                );
            }
            crumbs = crumbs.child(if position == last {
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded(px(4.0))
                    .bg(theme.secondary)
                    .text_color(theme.primary)
                    .font_semibold()
                    .child(Icon::new(icon).small())
                    .child(label)
                    .into_any_element()
            } else {
                let target = folder.to_path_buf();
                Button::new(("space-map-crumb", position))
                    .small()
                    .ghost()
                    .icon(Icon::new(icon))
                    .label(label)
                    .disabled(self.loading)
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.space_map.open_folder(target.clone(), cx);
                    }))
                    .into_any_element()
            });
        }
        div().flex().flex_col().gap_1().child(crumbs).child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .line_clamp(2)
                .child(self.folder.display().to_string()),
        )
    }

    fn size_list(&self, summary: &FolderSummary, cx: &Context<Workspace>) -> impl IntoElement {
        let theme = cx.theme();
        let header = div()
            .flex()
            .gap_3()
            .px_3()
            .py_1()
            .text_xs()
            .text_color(theme.muted_foreground)
            .border_b_1()
            .border_color(theme.border)
            .child(div().flex_1().child("Name"))
            .child(div().w(px(90.0)).text_right().child("Size"))
            .child(div().w(px(120.0)).child("% of folder"))
            .child(div().w(px(64.0)).text_right().child("Files"))
            .child(div().w(px(24.0)));
        let visible: Vec<usize> = summary
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.matches(entry))
            .map(|(index, _)| index)
            .collect();
        let rows = uniform_list(
            "space-map-rows",
            visible.len(),
            cx.processor(move |workspace, range: std::ops::Range<usize>, _, cx| {
                let map = &workspace.space_map;
                let Some(summary) = &map.summary else {
                    return Vec::new();
                };
                visible[range]
                    .iter()
                    .filter_map(|&index| map.size_row(summary, index, cx))
                    .collect()
            }),
        )
        .flex_1()
        .w_full();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(340.0))
            .min_h(px(MIN_LIST_HEIGHT))
            .text_sm()
            .border_1()
            .border_color(theme.border)
            .child(header)
            .child(rows)
    }

    /// The size-list row for `summary.entries[index]`, at the list's fixed row height.
    fn size_row(
        &self,
        summary: &FolderSummary,
        index: usize,
        cx: &Context<Workspace>,
    ) -> Option<AnyElement> {
        let theme = cx.theme();
        let entry = summary.entries.get(index)?;
        let share = fraction(entry.logical_bytes, summary.logical_bytes);
        let selected = self.selected == Some(index);
        let name = entry.name.clone();
        div()
            .id(("space-map-row", index))
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .h(px(ROW_HEIGHT))
            .border_b_1()
            .border_color(theme.border)
            .cursor_pointer()
            .when(selected, |row| row.bg(theme.list_active))
            .hover(|row| row.bg(theme.list_hover))
            .on_click(cx.listener(move |workspace, _, _, cx| {
                workspace.space_map.choose(index, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        img(crate::file_icons::icon_path(&entry.name, entry.is_folder))
                            .size(px(16.0))
                            .flex_none(),
                    )
                    // Without a zero minimum width a long name pushes into the Size column.
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_ellipsis()
                            .when(entry.is_folder, |name| name.font_semibold())
                            .child(entry_label(entry)),
                    ),
            )
            .child(
                div()
                    .w(px(90.0))
                    .text_right()
                    .child(format_bytes(entry.logical_bytes)),
            )
            .child(
                div()
                    .w(px(120.0))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .h(px(8.0))
                            .bg(theme.muted)
                            .child(div().h_full().w(relative(share)).bg(theme.primary)),
                    )
                    .child(
                        div()
                            .w(px(48.0))
                            .text_right()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(format!("{:.1}%", share * 100.0)),
                    ),
            )
            .child(
                div()
                    .w(px(64.0))
                    .text_right()
                    .text_color(theme.muted_foreground)
                    .child(entry.files.to_string()),
            )
            .child(
                Button::new(("space-map-trash", index))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Trash))
                    .tooltip("Move to Trash")
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(scan) = workspace.space_map.scan.clone() {
                            let path = workspace.space_map.folder.join(&name);
                            workspace.ask_trash(scan, path, cx);
                        }
                    })),
            )
            .into_any_element()
            .into()
    }

    /// A clickable treemap laid out for `width` × `height`; it stretches to its container's width.
    /// `id` keeps block ids distinct when one window shows two treemaps.
    fn treemap(
        &self,
        id: &'static str,
        summary: &FolderSummary,
        width: f32,
        fixed_height: Option<f32>,
        cx: &Context<Workspace>,
    ) -> AnyElement {
        if let Some(tree) = &self.tree {
            return self
                .deep_treemap(id, tree.clone(), fixed_height, cx)
                .into_any_element();
        }
        let theme = cx.theme();
        let entries = &summary.entries[..summary.entries.len().min(MAX_BLOCKS)];
        let sizes: Vec<u64> = entries.iter().map(|entry| entry.logical_bytes).collect();
        // Without a fixed height the map fills its container; lay it out for a typical one.
        let height = fixed_height.unwrap_or(width * 0.7);
        // Boxes float on the app background, which also shows in the gaps between them.
        let map = div()
            .relative()
            .w_full()
            .rounded(px(14.0))
            .bg(theme.background)
            .overflow_hidden();
        let mut map = match fixed_height {
            // Keep its height inside a crowded column instead of shrinking away.
            Some(height) => map.h(px(height)).flex_shrink_0(),
            None => map.h_full(),
        };
        for block in treemap(&sizes, width / height) {
            let entry = &entries[block.index];
            let index = block.index;
            let (block_width, block_height) = (block.width * width, block.height * height);
            let label = BoxLabel::fits(block_width, block_height);
            // Too small to see: leave the gap showing rather than draw a dot.
            if block_width < 3.0 || block_height < 3.0 {
                continue;
            }
            let (box_width, box_height) = (block_width - 2.0 * GUTTER, block_height - 2.0 * GUTTER);
            // A gutter around each box lets its shadow separate it from its neighbours.
            map = map.child(
                div()
                    .id((id, index))
                    .absolute()
                    .left(relative(block.x))
                    .top(relative(block.y))
                    .w(relative(block.width))
                    .h(relative(block.height))
                    .p(px(GUTTER))
                    .cursor_pointer()
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.space_map.choose(index, cx);
                    }))
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .p(px(BOX_PADDING))
                            .rounded(px(corner(box_width, box_height, 10.0)))
                            .overflow_hidden()
                            .bg(box_fill(type_color(entry.main_type)))
                            .shadow(box_shadow(
                                4.0,
                                (self.selected == Some(index)).then_some(theme.foreground),
                            ))
                            .text_xs()
                            .text_color(on_type_color())
                            .child(label.render(entry)),
                    ),
            );
        }
        map.into_any_element()
    }

    /// Every folder level of `tree` on one canvas. Hovering names the box under the mouse.
    fn deep_treemap(
        &self,
        id: &'static str,
        tree: Rc<SpaceNode>,
        fixed_height: Option<f32>,
        cx: &Context<Workspace>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let selected_child = self
            .selected
            .and_then(|index| self.summary.as_ref()?.entries.get(index))
            .and_then(|entry| {
                tree.children
                    .iter()
                    .position(|child| child.name == entry.name)
            });
        let hovered_tile = self
            .hovered
            .filter(|(map, _)| *map == id)
            .map(|(_, tile)| tile);
        let caption = hovered_tile
            .and_then(|tile| deep::hit(&self.layouts, id, tile))
            .map(|hit| {
                let name = match (hit.small_entries, hit.path.as_os_str().is_empty()) {
                    (true, true) => "Small files".to_owned(),
                    (true, false) => format!("{} · small files", hit.path.display()),
                    (false, _) => hit.path.display().to_string(),
                };
                format!("{name} · {}", format_bytes(hit.logical_bytes))
            });
        let map = div()
            .id(id)
            .relative()
            .w_full()
            .overflow_hidden()
            .cursor_pointer()
            .child(deep::deep_canvas(
                id,
                tree,
                self.layouts.clone(),
                deep::Highlight {
                    selected_child,
                    hovered_tile,
                    ring: theme.foreground,
                    small_entries: theme.muted,
                    background: theme.background,
                    query: self.query.clone(),
                    found: theme.primary,
                },
            ))
            .on_mouse_move(
                cx.listener(move |workspace, event: &MouseMoveEvent, _, cx| {
                    let map = &mut workspace.space_map;
                    let hovered =
                        deep::tile_at(&map.layouts, id, event.position).map(|tile| (id, tile));
                    if map.hovered != hovered {
                        map.hovered = hovered;
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(move |workspace, hovered: &bool, _, cx| {
                let map = &mut workspace.space_map;
                if !*hovered && map.hovered.is_some_and(|(map, _)| map == id) {
                    map.hovered = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |workspace, event: &ClickEvent, _, cx| {
                let map = &mut workspace.space_map;
                let hit = deep::tile_at(&map.layouts, id, event.position())
                    .and_then(|tile| deep::hit(&map.layouts, id, tile));
                if let Some(hit) = hit {
                    map.open_hit(hit, cx);
                }
            }))
            .when_some(caption, |map, caption| {
                map.child(
                    div()
                        .absolute()
                        .left_2()
                        .bottom_2()
                        .max_w(relative(0.9))
                        .px_2()
                        .py_1()
                        .rounded(px(6.0))
                        .bg(theme.popover)
                        .text_color(theme.popover_foreground)
                        .text_xs()
                        .text_ellipsis()
                        .child(caption),
                )
            });
        match fixed_height {
            Some(height) => map.h(px(height)).flex_shrink_0(),
            None => map.h_full(),
        }
    }

    fn inspector(
        &self,
        scan: &SavedScan,
        summary: &FolderSummary,
        cx: &Context<Workspace>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let selected = self.selected.and_then(|index| summary.entries.get(index));
        let (name, path, bytes, files) = match selected {
            Some(entry) => (
                entry_label(entry),
                self.folder.join(&entry.name),
                entry.logical_bytes,
                entry.files,
            ),
            None => (
                self.folder.file_name().map_or_else(
                    || self.folder.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                self.folder.clone(),
                summary.logical_bytes,
                summary.files,
            ),
        };
        let fact = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .p_2()
                .bg(theme.muted)
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(div().font_semibold().child(value))
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .child(div().font_semibold().text_ellipsis().child(name))
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .line_clamp(3)
                    .child(path.display().to_string()),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(fact("Logical size", format_bytes(bytes)))
                    .child(fact("Files", files.to_string()))
                    .child(fact(
                        "Of scan",
                        format!(
                            "{:.1}%",
                            fraction(bytes, scan.progress.logical_bytes) * 100.0
                        ),
                    )),
            );
        panel = panel.child(open_file::buttons("space-map-open", &path));
        // The scan root itself can't be moved; anything inside it can.
        if path != scan.root {
            let scan = scan.clone();
            panel = panel.child(
                div().flex().child(
                    Button::new("space-map-inspector-trash")
                        .small()
                        .outline()
                        .icon(Icon::new(IconName::Trash))
                        .label("Move to Trash")
                        .on_click(cx.listener(move |workspace, _, _, cx| {
                            workspace.ask_trash(scan.clone(), path.clone(), cx);
                        })),
                ),
            );
        }
        if selected.is_none() {
            let largest = summary.types.first().map_or(1, |total| total.logical_bytes);
            for total in summary.types.iter().take(5) {
                panel = panel.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(div().size(px(8.0)).bg(type_color(total.file_type)))
                        .child(div().w(px(150.0)).child(total.file_type))
                        .child(
                            div().flex_1().h(px(6.0)).bg(theme.muted).child(
                                div()
                                    .h_full()
                                    .w(relative(fraction(total.logical_bytes, largest)))
                                    .bg(type_color(total.file_type)),
                            ),
                        )
                        .child(
                            div()
                                .w(px(70.0))
                                .text_right()
                                .text_color(theme.muted_foreground)
                                .child(format_bytes(total.logical_bytes)),
                        ),
                );
            }
        }
        panel
    }
}

/// How much of an entry's name a treemap box can show, step by step as it gets smaller:
/// name and size, then the name, then only its file-type icon, then nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BoxLabel {
    NameAndSize,
    Name,
    Icon,
    Blank,
}

impl BoxLabel {
    fn fits(width: f32, height: f32) -> Self {
        if width >= 64.0 && height >= 46.0 {
            Self::NameAndSize
        } else if width >= 40.0 && height >= 27.0 {
            Self::Name
        } else if width >= 20.0 && height >= 20.0 {
            Self::Icon
        } else {
            Self::Blank
        }
    }

    /// The name is bold in full ink; the size underneath is the same ink, dimmed.
    fn render(self, entry: &FolderEntry) -> gpui_kit::AnyElement {
        let name = || {
            div()
                .text_ellipsis()
                .font_semibold()
                .child(entry_label(entry))
        };
        match self {
            Self::NameAndSize => div()
                .child(name())
                .child(
                    div()
                        .text_color(Hsla {
                            a: 0.62,
                            ..on_type_color()
                        })
                        .child(format_bytes(entry.logical_bytes)),
                )
                .into_any_element(),
            Self::Name => name().into_any_element(),
            Self::Icon => img(crate::file_icons::icon_path(&entry.name, entry.is_folder))
                .size(px(14.0))
                .into_any_element(),
            Self::Blank => div().into_any_element(),
        }
    }
}

/// A box's fill: its type colour lightened toward the top-left and deepened toward the
/// bottom-right. The same gradient on every box keeps neighbours of similar size distinct.
fn box_fill(color: Hsla) -> gpui_kit::Background {
    let lighter = Hsla {
        l: (color.l + 0.08).min(0.95),
        ..color
    };
    let darker = Hsla {
        l: (color.l - 0.10).max(0.05),
        ..color
    };
    gpui_kit::linear_gradient(
        135.0,
        gpui_kit::linear_color_stop(lighter, 0.0),
        gpui_kit::linear_color_stop(darker, 1.0),
    )
}

/// Shadows that make a box float instead of drawing a border: a drop shadow `lift` pixels
/// deep, plus a ring when the box is selected.
fn box_shadow(lift: f32, selected: Option<Hsla>) -> Vec<gpui_kit::BoxShadow> {
    let mut shadows = vec![gpui_kit::BoxShadow {
        color: gpui_kit::hsla(0.0, 0.0, 0.0, 0.4),
        offset: gpui_kit::point(px(0.0), px(lift)),
        blur_radius: px(lift * 3.0),
        spread_radius: px(0.0),
        inset: false,
    }];
    shadows.extend(selected.map(|color| gpui_kit::BoxShadow {
        color,
        offset: gpui_kit::point(px(0.0), px(0.0)),
        blur_radius: px(0.0),
        spread_radius: px(2.0),
        inset: false,
    }));
    shadows
}

/// Space around each top-level box, so its shadow separates it from its neighbours.
const GUTTER: f32 = 1.5;
/// Space between a box's edge and its label.
const BOX_PADDING: f32 = 5.0;

/// A corner radius no more than a third of the box's shorter side, so small boxes stay
/// boxes instead of turning into pills and dots.
fn corner(width: f32, height: f32, largest: f32) -> f32 {
    largest.min(width.min(height) / 3.0).max(0.0)
}

/// The years worth a bar: at least 2% of the busiest year's bytes, the latest ten of them,
/// so a few stray old files don't stretch the graph across decades.
fn active_years(years: &[(i32, u64)]) -> Vec<&(i32, u64)> {
    let busiest = years.iter().map(|(_, bytes)| *bytes).max().unwrap_or(0);
    let mut active: Vec<_> = years
        .iter()
        .filter(|(_, bytes)| *bytes * 50 >= busiest)
        .collect();
    let skip = active.len().saturating_sub(10);
    active.drain(..skip);
    active
}

fn entry_label(entry: &FolderEntry) -> String {
    entry.name.to_string_lossy().into_owned()
}

fn fraction(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        0.0
    } else {
        (part as f64 / whole as f64) as f32
    }
}

/// A treemap block, in fractions of the map's width and height.
#[derive(Debug)]
struct Block {
    index: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// Squarified treemap of `sizes`, which must be sorted largest first. Zero sizes get no block.
fn treemap(sizes: &[u64], aspect: f32) -> Vec<Block> {
    let total: f64 = sizes.iter().map(|&size| size as f64).sum();
    if total == 0.0 {
        return Vec::new();
    }
    let aspect = f64::from(aspect);
    let (mut x, mut y, mut width, mut height) = (0.0, 0.0, aspect, 1.0);
    let areas: Vec<(usize, f64)> = sizes
        .iter()
        .enumerate()
        .filter(|(_, size)| **size > 0)
        .map(|(index, &size)| (index, size as f64 / total * aspect))
        .collect();
    let mut blocks = Vec::with_capacity(areas.len());
    let mut start = 0;
    while start < areas.len() {
        let side = f64::min(width, height);
        let mut end = start + 1;
        let mut best = worst_ratio(&areas[start..end], side);
        while end < areas.len() {
            let next = worst_ratio(&areas[start..=end], side);
            if next > best {
                break;
            }
            best = next;
            end += 1;
        }
        let row = &areas[start..end];
        let thickness = row.iter().map(|(_, area)| area).sum::<f64>() / side;
        let mut offset = 0.0;
        for &(index, area) in row {
            let length = area / thickness;
            let (left, top, block_width, block_height) = if width >= height {
                (x, y + offset, thickness, length)
            } else {
                (x + offset, y, length, thickness)
            };
            blocks.push(Block {
                index,
                x: (left / aspect) as f32,
                y: top as f32,
                width: (block_width / aspect) as f32,
                height: block_height as f32,
            });
            offset += length;
        }
        if width >= height {
            x += thickness;
            width -= thickness;
        } else {
            y += thickness;
            height -= thickness;
        }
        start = end;
    }
    blocks
}

/// The worst aspect ratio in a row laid along `side`; lower is squarer.
fn worst_ratio(row: &[(usize, f64)], side: f64) -> f64 {
    let sum: f64 = row.iter().map(|(_, area)| area).sum();
    let largest = row.iter().map(|(_, area)| *area).fold(0.0, f64::max);
    let smallest = row
        .iter()
        .map(|(_, area)| *area)
        .fold(f64::INFINITY, f64::min);
    f64::max(
        side * side * largest / (sum * sum),
        sum * sum / (side * side * smallest),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_labels_shrink_step_by_step_and_years_skip_stray_files() {
        assert_eq!(BoxLabel::fits(120.0, 60.0), BoxLabel::NameAndSize);
        assert_eq!(BoxLabel::fits(60.0, 30.0), BoxLabel::Name);
        assert_eq!(BoxLabel::fits(24.0, 24.0), BoxLabel::Icon);
        assert_eq!(BoxLabel::fits(10.0, 40.0), BoxLabel::Blank);
        let mut years: Vec<(i32, u64)> = (2000..2026).map(|year| (year, 1_000)).collect();
        years[0].1 = 10;
        let active = active_years(&years);
        assert_eq!(active.len(), 10);
        assert_eq!(active.first().map(|(year, _)| *year), Some(2016));
        assert!(
            active_years(&[(1999, 1), (2024, 1_000)])
                .iter()
                .all(|(year, _)| *year == 2024)
        );
    }

    #[test]
    fn treemap_tiles_the_whole_map_without_overlap() {
        let sizes = [400, 300, 120, 80, 50, 30, 15, 5, 0];
        let blocks = treemap(&sizes, 1.4);
        assert_eq!(blocks.len(), 8, "zero-sized entries get no block");
        let area: f32 = blocks.iter().map(|block| block.width * block.height).sum();
        assert!((area - 1.0).abs() < 1e-4, "blocks cover the map: {area}");
        for block in &blocks {
            assert!(block.x >= -1e-6 && block.y >= -1e-6);
            assert!(block.x + block.width <= 1.0 + 1e-4 && block.y + block.height <= 1.0 + 1e-4);
            let share = sizes[block.index] as f32 / 1000.0;
            assert!((block.width * block.height - share).abs() < 1e-4);
        }
        for (position, first) in blocks.iter().enumerate() {
            for second in &blocks[position + 1..] {
                let overlap_x =
                    (first.x + first.width).min(second.x + second.width) - first.x.max(second.x);
                let overlap_y =
                    (first.y + first.height).min(second.y + second.height) - first.y.max(second.y);
                assert!(
                    overlap_x <= 1e-4 || overlap_y <= 1e-4,
                    "{first:?} overlaps {second:?}"
                );
            }
        }
        assert!(treemap(&[0, 0], 1.0).is_empty());
    }
}
