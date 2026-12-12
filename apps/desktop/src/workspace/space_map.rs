//! Space Map: a saved scan's folders by size, drawn as a deep treemap with breadcrumbs,
//! plus the capacity header's numbers and the details panel's folder facts.

use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task, Window, div, img, px, relative,
};
use scan_engine::{VolumeSpace, volume_space};
use scan_store::{FolderEntry, FolderSummary, SavedScan, SpaceNode};

use super::theme::{on_type_color, type_color};
use super::ui::{self, Variant, color};
use super::{Workspace, scan::format_bytes, storage};

mod deep;

/// Treemap blocks for one folder before the deep tree loads.
const MAX_BLOCKS: usize = 60;
/// The page treemap's element id.
const MAP_ID: &str = "space-map-block";
const TREEMAP_HEIGHT: f32 = 360.0;
/// Lays out the quick treemap for this width; it stretches to the card.
const QUICK_LAYOUT_WIDTH: f32 = 900.0;
/// The deep treemap's size floor: entries under this share of the folder fold into their
/// parent. At 1/50,000 a kept entry still covers about 10 px² of a 700 × 700 map.
const TREE_DETAIL: u64 = 50_000;
/// Segments in the capacity bar: the scan root's largest entries.
const CAPACITY_SEGMENTS: usize = 7;

/// What the details panel shows when no file is picked in the table: the box picked in
/// the treemap, or the open folder.
pub(super) struct FolderFocus {
    pub name: String,
    pub path: PathBuf,
    pub is_folder: bool,
    pub logical_bytes: u64,
    pub files: u64,
    /// The scan root can't be moved to Trash.
    pub is_root: bool,
}

#[derive(Default)]
pub(super) struct SpaceMap {
    scan: Option<SavedScan>,
    pub(super) folder: PathBuf,
    pub(super) summary: Option<FolderSummary>,
    /// Position in `summary.entries` picked in the treemap.
    selected: Option<usize>,
    loading: bool,
    error: Option<String>,
    request: Option<Task<()>>,
    disk_request: Option<Task<()>>,
    /// The scan volume's capacity and free space, for the capacity header.
    disk: Option<VolumeSpace>,
    /// The scan root's largest entries, for the capacity bar.
    root_entries: Vec<(String, u64)>,
    /// Everything beneath `folder` for the deep treemap; until it loads, the map shows
    /// `summary`'s top level.
    tree: Option<Rc<SpaceNode>>,
    tree_request: Option<Task<()>>,
    layouts: deep::LayoutCache,
    /// The deep treemap box under the mouse.
    hovered: Option<u32>,
    /// The top-bar search, lowercase and trimmed; it lights up matching boxes at every
    /// depth and stays while you open folders.
    query: String,
    /// An entry to select once the open folder has loaded, for `reveal`.
    reveal_name: Option<std::ffi::OsString>,
}

impl SpaceMap {
    pub(super) fn new(_: &mut Window, _: &mut Context<Workspace>) -> Self {
        Self::default()
    }

    /// Lights up boxes whose names contain `query`.
    pub(super) fn search_for(&mut self, query: &str) {
        self.query = query.to_lowercase();
    }

    /// Shows `scan` from its root, or keeps the current folder when it is already open.
    pub(super) fn open(&mut self, scan: Option<SavedScan>, cx: &mut Context<Workspace>) {
        let same_scan = self.scan.as_ref().map(|scan| scan.id) == scan.as_ref().map(|scan| scan.id);
        self.scan = scan;
        if !same_scan {
            self.root_entries.clear();
            self.load_disk(cx);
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

    pub(super) fn disk(&self) -> Option<VolumeSpace> {
        self.disk
    }

    pub(super) fn root_entries(&self) -> &[(String, u64)] {
        &self.root_entries
    }

    /// The open folder's name, for the Files card's scope control.
    pub(super) fn folder_name(&self) -> Option<String> {
        self.scan.as_ref()?;
        Some(display_name(&self.folder))
    }

    /// Loads the scan volume's capacity and free space, off the UI thread.
    fn load_disk(&mut self, cx: &mut Context<Workspace>) {
        self.disk = None;
        let Some(scan) = &self.scan else {
            self.disk_request = None;
            return;
        };
        let scan_id = scan.id;
        let root = scan.root.clone();
        self.disk_request = Some(cx.spawn(async move |workspace, cx| {
            let disk = cx
                .background_spawn(async move { volume_space(&root).ok() })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                if workspace.space_map.scan_id() != Some(scan_id) {
                    return;
                }
                workspace.space_map.disk = disk;
                cx.notify();
            });
        }));
    }

    /// Opens `path`'s folder and selects it there, so the map and details show it. A path
    /// outside the open scan is ignored and returns false.
    pub(super) fn reveal(&mut self, path: &std::path::Path, cx: &mut Context<Workspace>) -> bool {
        let Some(scan) = &self.scan else {
            return false;
        };
        if !path.starts_with(&scan.root) {
            return false;
        }
        match (path == scan.root, path.parent(), path.file_name()) {
            (false, Some(parent), Some(name)) => {
                let parent = parent.to_path_buf();
                self.reveal_name = Some(name.to_os_string());
                self.open_folder(parent, cx);
            }
            _ => {
                let root = scan.root.clone();
                self.reveal_name = None;
                self.open_folder(root, cx);
            }
        }
        true
    }

    pub(super) fn open_folder(&mut self, folder: PathBuf, cx: &mut Context<Workspace>) {
        let Some(scan) = &self.scan else {
            return;
        };
        let scan_id = scan.id;
        let is_root = folder == scan.root;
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
                        if is_root {
                            map.root_entries = summary
                                .entries
                                .iter()
                                .take(CAPACITY_SEGMENTS)
                                .map(|entry| (entry_label(entry), entry.logical_bytes))
                                .collect();
                        }
                        if let Some(name) = map.reveal_name.take() {
                            map.selected =
                                summary.entries.iter().position(|entry| entry.name == name);
                        }
                        map.summary = Some(summary);
                        map.load_tree(cx);
                    }
                    Err(error) => map.error = Some(format!("Could not total folders: {error}")),
                }
                // The Files card follows the map when scoped to its folder.
                workspace.results.follow_folder(&folder, cx);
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

    /// A click in the deep treemap: a top-level file shows in the details panel; anything
    /// else opens the deepest folder holding it.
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

    /// Opens a folder entry, or shows a file entry in the details panel.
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

    /// The picked box or the open folder, for the details panel.
    pub(super) fn focus(&self) -> Option<FolderFocus> {
        let scan = self.scan.as_ref()?;
        let summary = self.summary.as_ref()?;
        Some(
            match self.selected.and_then(|index| summary.entries.get(index)) {
                Some(entry) => FolderFocus {
                    name: entry_label(entry),
                    path: self.folder.join(&entry.name),
                    is_folder: entry.is_folder,
                    logical_bytes: entry.logical_bytes,
                    files: entry.files,
                    is_root: false,
                },
                None => FolderFocus {
                    name: display_name(&self.folder),
                    path: self.folder.clone(),
                    is_folder: true,
                    logical_bytes: summary.logical_bytes,
                    files: summary.files,
                    is_root: self.folder == scan.root,
                },
            },
        )
    }

    /// The treemap card: breadcrumbs and Up over the map, or a one-line state.
    pub(super) fn card(&self, cx: &Context<Workspace>) -> Div {
        let card = ui::card()
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(12.))
            .min_w(px(0.));
        let Some(scan) = &self.scan else {
            return card.child(muted_line("No scan yet. Choose a folder and scan it."));
        };
        let card = card.child(self.breadcrumbs(scan, cx));
        if self.loading {
            return card.child(muted_line("Totalling folders…"));
        }
        if let Some(error) = &self.error {
            return card.child(super::results::error_text(error.clone()));
        }
        match &self.summary {
            Some(summary) if !summary.entries.is_empty() => card.child(self.treemap(summary, cx)),
            Some(_) => card.child(muted_line("No indexed files in this folder.")),
            None => card,
        }
    }

    /// The scan root, then each folder below it, each clickable, then Up on the right.
    fn breadcrumbs(&self, scan: &SavedScan, cx: &Context<Workspace>) -> Div {
        let mut folders: Vec<&Path> = self
            .folder
            .ancestors()
            .take_while(|folder| folder.starts_with(&scan.root))
            .collect();
        folders.reverse();
        let last = folders.len().saturating_sub(1);
        let mut crumbs = div()
            .flex()
            .flex_wrap()
            .flex_1()
            .min_w(px(0.))
            .items_center()
            .gap(px(6.));
        for (position, folder) in folders.into_iter().enumerate() {
            if position > 0 {
                crumbs = crumbs.child("›");
            }
            let label = display_name(folder);
            crumbs = crumbs.child(if position == last {
                div()
                    .text_color(color(ui::INK))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label)
                    .into_any_element()
            } else {
                let target = folder.to_path_buf();
                div()
                    .id(("space-map-crumb", position))
                    .cursor_pointer()
                    .hover(|crumb| crumb.text_color(color(ui::INK)))
                    .child(label)
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.results.clear_selection();
                        workspace.space_map.open_folder(target.clone(), cx);
                    }))
                    .into_any_element()
            });
        }
        let found = (!self.query.is_empty())
            .then(|| deep::match_count(&self.layouts, MAP_ID, &self.query))
            .flatten()
            .map(|boxes| {
                let plural = if boxes == 1 { "" } else { "es" };
                div()
                    .text_xs()
                    .child(format!("{boxes} matching box{plural}"))
            });
        let at_root = self.folder == scan.root;
        let up = ui::button("space-map-up", "", Variant::Quiet, !at_root, true)
            .px(px(8.))
            .py(px(4.))
            .child(Icon::new(IconName::ArrowUp).small())
            .child("Up")
            .when(!at_root, |up| {
                up.on_click(cx.listener(|workspace, _, _, cx| {
                    workspace.results.clear_selection();
                    let map = &mut workspace.space_map;
                    if let Some(parent) = map.folder.parent() {
                        let parent = parent.to_path_buf();
                        map.open_folder(parent, cx);
                    }
                }))
            });
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .text_size(px(13.))
            .text_color(color(ui::MUTED))
            .child(crumbs)
            .children(found)
            .child(up)
    }

    /// The deep treemap once the tree loads; before then, the folder's top level.
    fn treemap(&self, summary: &FolderSummary, cx: &Context<Workspace>) -> AnyElement {
        if let Some(tree) = &self.tree {
            return self.deep_treemap(tree.clone(), cx).into_any_element();
        }
        let entries = &summary.entries[..summary.entries.len().min(MAX_BLOCKS)];
        let sizes: Vec<u64> = entries.iter().map(|entry| entry.logical_bytes).collect();
        let (width, height) = (QUICK_LAYOUT_WIDTH, TREEMAP_HEIGHT);
        let mut map = div()
            .relative()
            .w_full()
            .h(px(height))
            .flex_none()
            .overflow_hidden();
        for block in treemap(&sizes, width / height) {
            let entry = &entries[block.index];
            let index = block.index;
            let (block_width, block_height) = (block.width * width, block.height * height);
            // Too small to see: leave the gap showing rather than draw a dot.
            if block_width < 4.0 || block_height < 4.0 {
                continue;
            }
            let selected = self.selected == Some(index);
            map = map.child(
                div()
                    .id(("space-map-quick", index))
                    .absolute()
                    .left(relative(block.x))
                    .top(relative(block.y))
                    .w(relative(block.width))
                    .h(relative(block.height))
                    .p(px(3.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.results.clear_selection();
                        workspace.space_map.choose(index, cx);
                    }))
                    .child(
                        div()
                            .size_full()
                            .p(px(10.))
                            .rounded(px(corner(block_width, block_height, 10.0)))
                            .overflow_hidden()
                            .border_1()
                            .border_color(Hsla {
                                a: 0.06,
                                ..on_type_color()
                            })
                            .when(selected, |tile| {
                                tile.border_2().border_color(color(ui::ACCENT_TEXT))
                            })
                            .bg(tint(type_color(entry.main_type), 0.7))
                            .text_color(on_type_color())
                            .child(BoxLabel::fits(block_width, block_height).render(entry)),
                    ),
            );
        }
        map.into_any_element()
    }

    /// Every folder level of `tree` on one canvas. Hovering names the box under the mouse.
    fn deep_treemap(&self, tree: Rc<SpaceNode>, cx: &Context<Workspace>) -> impl IntoElement {
        let selected_child = self
            .selected
            .and_then(|index| self.summary.as_ref()?.entries.get(index))
            .and_then(|entry| {
                tree.children
                    .iter()
                    .position(|child| child.name == entry.name)
            });
        let caption = self
            .hovered
            .and_then(|tile| deep::hit(&self.layouts, MAP_ID, tile))
            .map(|hit| {
                let name = match (hit.small_entries, hit.path.as_os_str().is_empty()) {
                    (true, true) => "Small files".to_owned(),
                    (true, false) => format!("{} · small files", hit.path.display()),
                    (false, _) => hit.path.display().to_string(),
                };
                format!("{name} · {}", format_bytes(hit.logical_bytes))
            });
        div()
            .id(MAP_ID)
            .relative()
            .w_full()
            .h(px(TREEMAP_HEIGHT))
            .flex_none()
            .overflow_hidden()
            .cursor_pointer()
            .child(deep::deep_canvas(
                MAP_ID,
                tree,
                self.layouts.clone(),
                deep::Highlight {
                    selected_child,
                    hovered_tile: self.hovered,
                    query: self.query.clone(),
                },
            ))
            .on_mouse_move(
                cx.listener(move |workspace, event: &MouseMoveEvent, _, cx| {
                    let map = &mut workspace.space_map;
                    let hovered = deep::tile_at(&map.layouts, MAP_ID, event.position);
                    if map.hovered != hovered {
                        map.hovered = hovered;
                        cx.notify();
                    }
                }),
            )
            .on_hover(cx.listener(move |workspace, hovered: &bool, _, cx| {
                let map = &mut workspace.space_map;
                if !*hovered && map.hovered.is_some() {
                    map.hovered = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |workspace, event: &ClickEvent, _, cx| {
                workspace.results.clear_selection();
                let map = &mut workspace.space_map;
                let hit = deep::tile_at(&map.layouts, MAP_ID, event.position())
                    .and_then(|tile| deep::hit(&map.layouts, MAP_ID, tile));
                if let Some(hit) = hit {
                    map.open_hit(hit, cx);
                }
                cx.notify();
            }))
            .when_some(caption, |map, caption| {
                map.child(
                    div()
                        .absolute()
                        .left(px(10.))
                        .bottom(px(10.))
                        .max_w(relative(0.9))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .bg(Hsla {
                            a: 0.86,
                            ..color(ui::INK)
                        })
                        .text_color(color(ui::WHITE))
                        .text_xs()
                        .truncate()
                        .child(caption),
                )
            })
    }
}

fn muted_line(text: &'static str) -> Div {
    div()
        .text_size(px(13.))
        .text_color(color(ui::MUTED))
        .child(text)
}

/// A folder's last name, or the whole path for a drive root.
fn display_name(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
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

    /// The name is semibold; the size underneath is 12 px and greyer.
    fn render(self, entry: &FolderEntry) -> AnyElement {
        let name = || {
            div()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(entry_label(entry))
        };
        match self {
            Self::NameAndSize => div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(name())
                .child(
                    div()
                        .text_xs()
                        .text_color(gpui_kit::rgb(0x4b4b55))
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

/// A corner radius no more than a third of the box's shorter side, so small boxes stay
/// boxes instead of turning into pills and dots.
fn corner(width: f32, height: f32, largest: f32) -> f32 {
    largest.min(width.min(height) / 3.0).max(0.0)
}

/// `color` moved `amount` of the way to white, for the design's pale tiles.
fn tint(color: Hsla, amount: f32) -> Hsla {
    Hsla {
        l: color.l + (1.0 - color.l) * amount,
        ..color
    }
}

fn entry_label(entry: &FolderEntry) -> String {
    entry.name.to_string_lossy().into_owned()
}

pub(super) fn fraction(part: u64, whole: u64) -> f32 {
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
    fn box_labels_shrink_step_by_step_and_tints_stay_light() {
        assert_eq!(BoxLabel::fits(120.0, 60.0), BoxLabel::NameAndSize);
        assert_eq!(BoxLabel::fits(60.0, 30.0), BoxLabel::Name);
        assert_eq!(BoxLabel::fits(24.0, 24.0), BoxLabel::Icon);
        assert_eq!(BoxLabel::fits(10.0, 40.0), BoxLabel::Blank);
        let pale = tint(gpui_kit::rgb(0x6e8bff).into(), 0.5);
        assert!(pale.l > 0.8 && pale.l <= 1.0);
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
