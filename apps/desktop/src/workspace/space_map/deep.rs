//! The Space Map's deep treemap: every folder level, down to boxes a few pixels wide,
//! painted from one canvas so tens of thousands of boxes stay cheap.
//!
//! Layout runs only when the tree or the map's size changes. Each frame then paints one
//! quad per box, which GPUI sends to the GPU as one instanced batch, plus a capped set of
//! labels, the only per-box work that costs real CPU time.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{
    Background, BorderStyle, Bounds, ContentMask, Hsla, IntoElement, Pixels, Point, SharedString,
    Size, Styled as _, TextAlign, TextRun, Window, canvas, fill, outline, point, px, size,
};
use scan_store::SpaceNode;

use super::super::theme::{on_type_color, type_color};
use super::{box_fill, treemap};

/// Boxes narrower or shorter than this are left out; their bytes show as their folder.
const MIN_TILE: f32 = 3.0;
/// A safety cap: the tree's size floor normally keeps the map well under it.
const MAX_TILES: usize = 40_000;
/// Text is the costly part of a frame, so only this many boxes get a name.
const MAX_LABELS: usize = 300;
/// The folder colour showing around a folder's contents.
const FOLDER_PADDING: f32 = 2.0;
/// Room for a folder's name above its contents, when the folder is big enough to name.
const HEADER: f32 = 14.0;
const LABEL_SIZE: f32 = 10.0;
/// `Tile::child` for the box holding a folder's entries too small to draw.
const SMALL_ENTRIES: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileKind {
    File,
    /// `open` when its contents are drawn inside it.
    Folder {
        open: bool,
    },
    SmallEntries,
}

/// One painted box, in map pixels from the map's top-left corner.
#[derive(Debug)]
struct Tile {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    /// The folder tile holding this one; `None` at the top level.
    parent: Option<u32>,
    /// Position in the parent node's children, or `SMALL_ENTRIES`.
    child: u32,
    kind: TileKind,
    main_type: &'static str,
    label: Option<SharedString>,
}

impl Tile {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// A laid-out map, reused until its tree or size changes.
pub(super) struct DeepLayout {
    tree: Rc<SpaceNode>,
    size: Size<Pixels>,
    /// Where the map was last painted in the window, for mouse hits.
    origin: Point<Pixels>,
    tiles: Vec<Tile>,
    /// The search these flags answer, and whether each tile's name contains it.
    search: Option<(String, Vec<bool>)>,
}

/// Layouts by map id, so the page map and the footer's mini-map keep their own.
pub(super) type LayoutCache = Rc<RefCell<HashMap<&'static str, DeepLayout>>>;

/// What the mouse is over, relative to the map's folder.
pub(super) struct Hit {
    /// The entry's path below the map's folder. For left-out small entries, their folder.
    pub(super) path: PathBuf,
    pub(super) is_folder: bool,
    pub(super) small_entries: bool,
    pub(super) logical_bytes: u64,
}

/// Colours, and the boxes to ring: the selected top-level entry and the box under the mouse.
pub(super) struct Highlight {
    pub(super) selected_child: Option<usize>,
    pub(super) hovered_tile: Option<u32>,
    pub(super) ring: Hsla,
    pub(super) small_entries: Hsla,
    pub(super) background: Hsla,
    /// Lowercase search text; empty when not searching.
    pub(super) query: String,
    pub(super) found: Hsla,
}

/// The canvas for `tree`, filling its container.
pub(super) fn deep_canvas(
    id: &'static str,
    tree: Rc<SpaceNode>,
    cache: LayoutCache,
    highlight: Highlight,
) -> impl IntoElement {
    let query = highlight.query.clone();
    canvas(
        move |bounds, _, _| {
            {
                let mut layouts = cache.borrow_mut();
                let fresh = layouts.get(id).is_some_and(|layout| {
                    Rc::ptr_eq(&layout.tree, &tree) && layout.size == bounds.size
                });
                if !fresh {
                    let tiles = lay_out(&tree, bounds.size.width.into(), bounds.size.height.into());
                    layouts.insert(
                        id,
                        DeepLayout {
                            tree,
                            size: bounds.size,
                            origin: bounds.origin,
                            tiles,
                            search: None,
                        },
                    );
                }
                if let Some(layout) = layouts.get_mut(id) {
                    layout.origin = bounds.origin;
                    refresh_search(layout, &query);
                }
            }
            cache
        },
        move |bounds, cache, window, cx| {
            let layouts = cache.borrow();
            let Some(layout) = layouts.get(id) else {
                return;
            };
            paint(layout, bounds, &highlight, window, cx);
        },
    )
    .size_full()
}

/// The deepest box at window `position`, by tile index.
pub(super) fn tile_at(cache: &LayoutCache, id: &str, position: Point<Pixels>) -> Option<u32> {
    let layouts = cache.borrow();
    let layout = layouts.get(id)?;
    let x = f32::from(position.x - layout.origin.x);
    let y = f32::from(position.y - layout.origin.y);
    // Children follow their folder, so the last box containing the point is the deepest.
    let index = layout.tiles.iter().rposition(|tile| tile.contains(x, y))?;
    Some(index as u32)
}

/// The entry painted as `tile`, found by walking up to the top level and back down the tree.
pub(super) fn hit(cache: &LayoutCache, id: &str, tile: u32) -> Option<Hit> {
    let layouts = cache.borrow();
    let layout = layouts.get(id)?;
    let mut steps = Vec::new();
    let mut current = Some(tile);
    while let Some(index) = current {
        let tile = layout.tiles.get(index as usize)?;
        steps.push(tile.child);
        current = tile.parent;
    }
    let mut node: &SpaceNode = &layout.tree;
    let mut path = PathBuf::new();
    for &child in steps.iter().rev() {
        if child == SMALL_ENTRIES {
            return Some(Hit {
                path,
                is_folder: true,
                small_entries: true,
                logical_bytes: node.small_bytes,
            });
        }
        node = node.children.get(child as usize)?;
        path.push(&node.name);
    }
    Some(Hit {
        path,
        is_folder: node.is_folder,
        small_entries: false,
        logical_bytes: node.logical_bytes,
    })
}

/// How many boxes in map `id` match `query`, after bringing its flags up to date. `None`
/// until the map has been laid out.
pub(super) fn match_count(cache: &LayoutCache, id: &str, query: &str) -> Option<usize> {
    let mut layouts = cache.borrow_mut();
    let layout = layouts.get_mut(id)?;
    refresh_search(layout, query);
    let (_, found) = layout.search.as_ref()?;
    Some(found.iter().filter(|found| **found).count())
}

/// Recomputes which tiles' names contain `query`, unless they already answer it. Parents
/// come before their children, so one pass can resolve every tile's node.
fn refresh_search(layout: &mut DeepLayout, query: &str) {
    if layout
        .search
        .as_ref()
        .is_some_and(|(searched, _)| searched == query)
    {
        return;
    }
    let mut nodes: Vec<Option<&SpaceNode>> = Vec::with_capacity(layout.tiles.len());
    let mut found = Vec::with_capacity(layout.tiles.len());
    for tile in &layout.tiles {
        let folder = match tile.parent {
            Some(parent) => nodes[parent as usize],
            None => Some(&*layout.tree),
        };
        let node = folder.and_then(|folder| folder.children.get(tile.child as usize));
        found.push(
            !query.is_empty()
                && node
                    .is_some_and(|node| node.name.to_string_lossy().to_lowercase().contains(query)),
        );
        nodes.push(node);
    }
    layout.search = Some((query.to_owned(), found));
}

fn lay_out(tree: &SpaceNode, width: f32, height: f32) -> Vec<Tile> {
    let mut tiles = Vec::new();
    let mut labels = 0;
    if width >= MIN_TILE && height >= MIN_TILE {
        lay_out_folder(
            tree,
            (0.0, 0.0, width, height),
            None,
            &mut tiles,
            &mut labels,
        );
    }
    tiles
}

/// Squarifies `folder`'s children and its small-entries box into `area`, then each child
/// folder into its own box, depth first so every folder's tiles directly follow it.
fn lay_out_folder(
    folder: &SpaceNode,
    (x, y, width, height): (f32, f32, f32, f32),
    parent: Option<u32>,
    tiles: &mut Vec<Tile>,
    labels: &mut usize,
) {
    // Children are largest first; the small-entries box goes where its size puts it.
    let mut parts: Vec<(u64, u32)> = folder
        .children
        .iter()
        .enumerate()
        .map(|(index, child)| (child.logical_bytes, index as u32))
        .collect();
    if folder.small_bytes > 0 {
        let at = parts.partition_point(|(bytes, _)| *bytes >= folder.small_bytes);
        parts.insert(at, (folder.small_bytes, SMALL_ENTRIES));
    }
    let sizes: Vec<u64> = parts.iter().map(|(bytes, _)| *bytes).collect();
    for block in treemap(&sizes, width / height) {
        if tiles.len() >= MAX_TILES {
            return;
        }
        let tile_width = block.width * width;
        let tile_height = block.height * height;
        if tile_width < MIN_TILE || tile_height < MIN_TILE {
            continue;
        }
        let (tile_x, tile_y) = (x + block.x * width, y + block.y * height);
        let child = parts[block.index].1;
        let index = tiles.len() as u32;
        let node = folder.children.get(child as usize);
        let mut label = |fits: bool| {
            let name = node.filter(|_| fits && *labels < MAX_LABELS)?;
            *labels += 1;
            Some(SharedString::from(name.name.to_string_lossy().into_owned()))
        };
        let (kind, main_type, label) = match node {
            None => (TileKind::SmallEntries, "", None),
            Some(node) if node.is_folder => {
                let fits = tile_width >= 60.0 && tile_height >= 40.0;
                (
                    TileKind::Folder { open: false },
                    node.main_type,
                    label(fits),
                )
            }
            Some(node) => {
                let fits = tile_width >= 50.0 && tile_height >= 16.0;
                (TileKind::File, node.main_type, label(fits))
            }
        };
        let header = if label.is_some() && kind != TileKind::File {
            HEADER
        } else {
            FOLDER_PADDING
        };
        tiles.push(Tile {
            x: tile_x,
            y: tile_y,
            width: tile_width,
            height: tile_height,
            parent,
            child,
            kind,
            main_type,
            label,
        });
        let Some(node) = node.filter(|node| node.is_folder) else {
            continue;
        };
        let inner = (
            tile_x + FOLDER_PADDING,
            tile_y + header,
            tile_width - 2.0 * FOLDER_PADDING - 1.0,
            tile_height - header - FOLDER_PADDING - 1.0,
        );
        if inner.2 >= MIN_TILE && inner.3 >= MIN_TILE {
            lay_out_folder(node, inner, Some(index), tiles, labels);
            if tiles.len() > index as usize + 1 {
                tiles[index as usize].kind = TileKind::Folder { open: true };
            }
        }
    }
}

fn paint(
    layout: &DeepLayout,
    bounds: Bounds<Pixels>,
    highlight: &Highlight,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let tile_bounds = |tile: &Tile| {
        // One pixel off the right and bottom leaves a seam between neighbours.
        Bounds::new(
            bounds.origin + point(px(tile.x), px(tile.y)),
            size(
                px((tile.width - 1.0).max(1.0)),
                px((tile.height - 1.0).max(1.0)),
            ),
        )
    };
    window.paint_quad(fill(bounds, highlight.background));
    let found = layout
        .search
        .as_ref()
        .filter(|(query, _)| !query.is_empty())
        .map(|(_, found)| found);
    for (index, tile) in layout.tiles.iter().enumerate() {
        let mut color = type_color(tile.main_type);
        // While searching, files that don't match fade back so the matches stand out.
        if found.is_some_and(|found| !found[index])
            && !matches!(tile.kind, TileKind::Folder { open: true })
        {
            color.a = 0.25;
        }
        let background: Background = match tile.kind {
            TileKind::File | TileKind::Folder { open: false } => box_fill(color),
            // An open folder shows as a dark frame of its own colour around its contents.
            TileKind::Folder { open: true } => Hsla {
                l: color.l * 0.45,
                ..color
            }
            .into(),
            TileKind::SmallEntries => highlight.small_entries.into(),
        };
        window.paint_quad(fill(tile_bounds(tile), background));
    }

    let font = window.text_style().font();
    for tile in &layout.tiles {
        let Some(text) = &tile.label else {
            continue;
        };
        let color = match tile.kind {
            TileKind::Folder { open: true } => Hsla {
                a: 0.85,
                ..gpui_kit::white()
            },
            _ => on_type_color(),
        };
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text.clone(), px(LABEL_SIZE), &[run], None);
        let clip = tile_bounds(tile);
        let origin = clip.origin + point(px(3.0), px(1.0));
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            let _ = line.paint(origin, px(HEADER - 2.0), TextAlign::Left, None, window, cx);
        });
    }

    if let Some(found) = found {
        for (tile, _) in layout.tiles.iter().zip(found).filter(|(_, found)| **found) {
            window.paint_quad(outline(
                tile_bounds(tile),
                highlight.found,
                BorderStyle::Solid,
            ));
        }
    }

    let selected = highlight.selected_child.and_then(|child| {
        layout
            .tiles
            .iter()
            .find(|tile| tile.parent.is_none() && tile.child as usize == child)
    });
    let hovered = highlight
        .hovered_tile
        .and_then(|index| layout.tiles.get(index as usize));
    for tile in selected.into_iter().chain(hovered) {
        window.paint_quad(outline(
            tile_bounds(tile),
            highlight.ring,
            BorderStyle::Solid,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str, logical_bytes: u64, children: Vec<SpaceNode>, small: u64) -> SpaceNode {
        SpaceNode {
            name: name.into(),
            is_folder: !children.is_empty() || small > 0,
            logical_bytes,
            main_type: "Video",
            children,
            small_bytes: small,
        }
    }

    #[test]
    fn nests_every_level_and_finds_the_deepest_box() {
        let tree = Rc::new(node(
            "root",
            1_000,
            vec![
                node(
                    "Movies",
                    600,
                    vec![node("Old", 400, vec![node("clip.mp4", 400, vec![], 0)], 0)],
                    200,
                ),
                node("notes.txt", 400, vec![], 0),
            ],
            0,
        ));
        let tiles = lay_out(&tree, 400.0, 300.0);
        // Movies, its small entries, Old, clip.mp4, notes.txt.
        assert_eq!(tiles.len(), 5);
        assert_eq!(tiles[0].kind, TileKind::Folder { open: true });
        for tile in &tiles {
            let Some(parent) = tile.parent else { continue };
            let parent = &tiles[parent as usize];
            assert!(tile.x >= parent.x && tile.x + tile.width <= parent.x + parent.width + 1e-3);
            assert!(tile.y >= parent.y && tile.y + tile.height <= parent.y + parent.height + 1e-3);
        }

        let cache: LayoutCache = Rc::default();
        let clip = tiles
            .iter()
            .position(|tile| tile.label.as_deref() == Some("clip.mp4"))
            .unwrap();
        let (x, y) = (tiles[clip].x + 1.0, tiles[clip].y + 1.0);
        cache.borrow_mut().insert(
            "map",
            DeepLayout {
                tree,
                size: size(px(400.0), px(300.0)),
                origin: point(px(10.0), px(20.0)),
                tiles,
                search: None,
            },
        );
        let index = tile_at(&cache, "map", point(px(x + 10.0), px(y + 20.0))).unwrap();
        let hit = hit(&cache, "map", index).unwrap();
        assert_eq!(hit.path, PathBuf::from("Movies/Old/clip.mp4"));
        assert_eq!((hit.is_folder, hit.logical_bytes), (false, 400));
        // Searching matches names at every depth: Movies, Old and notes.txt contain "o".
        assert_eq!(match_count(&cache, "map", "o"), Some(3));
        assert_eq!(match_count(&cache, "map", "clip"), Some(1));
        assert_eq!(match_count(&cache, "map", ""), Some(0));
    }

    #[test]
    fn caps_the_box_count() {
        let files = (0..100_000)
            .map(|index| node(&format!("f{index}"), 1, vec![], 0))
            .collect();
        let tree = node("root", 100_000, files, 0);
        assert!(lay_out(&tree, 4_000.0, 4_000.0).len() <= MAX_TILES);
    }
}
