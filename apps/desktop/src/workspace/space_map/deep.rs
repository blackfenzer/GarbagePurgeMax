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
use std::sync::LazyLock;
use std::time::Instant;

use gpui_kit::{
    BorderStyle, Bounds, ContentMask, Corners, Edges, FontWeight, Hsla, IntoElement, Pixels, Point,
    SharedString, Size, Styled as _, TextAlign, TextRun, Window, canvas, linear_color_stop,
    linear_gradient, point, px, quad, rgb, size,
};
use scan_store::SpaceNode;

use super::super::scan::format_bytes;
use super::super::theme::{on_type_color, type_color};
use super::super::ui;
use super::{tint, treemap};

/// Boxes narrower or shorter than this are left out; their bytes show as their folder.
const MIN_TILE: f32 = 3.0;
/// A safety cap: the tree's size floor normally keeps the map well under it.
const MAX_TILES: usize = 40_000;
/// Text is the costly part of a frame, so only this many boxes get a name.
const MAX_LABELS: usize = 300;
/// The folder colour showing around a folder's contents.
const FOLDER_PADDING: f32 = 2.0;
/// A labelled nested folder's inset, so its label and children clear its frame.
const LABELLED_PADDING: f32 = 5.0;
/// Room for a folder's name above its contents, when the folder is big enough to name.
const HEADER: f32 = 19.0;
/// A nested label's inset from its box's top-left corner.
const LABEL_INSET: (f32, f32) = (6.0, 3.0);
const LABEL_SIZE: f32 = 10.0;
/// Top-level boxes, after the design's tiles: 6 px apart, 10 px padding and corners, and a
/// name and size above their contents.
const TOP_GAP: f32 = 6.0;
const TOP_PADDING: f32 = 10.0;
const TOP_HEADER: f32 = 46.0;
const TOP_RADIUS: f32 = 10.0;
const NESTED_RADIUS: f32 = 6.0;
const NAME_SIZE: f32 = 13.0;
const SIZE_SIZE: f32 = 12.0;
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
    /// The logical size under a top-level box's name.
    size_label: Option<SharedString>,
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

/// The boxes to ring: the selected top-level entry, the box under the mouse, and boxes
/// whose names contain the search.
pub(super) struct Highlight {
    pub(super) selected_child: Option<usize>,
    pub(super) hovered_tile: Option<u32>,
    /// Lowercase search text; empty when not searching.
    pub(super) query: String,
}

/// The selection ring: the rainbow's violet, since a painted outline takes one colour.
const RING: u32 = 0x8b5cf6;
const SMALL_ENTRIES_FILL: u32 = 0xf4f4f5;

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
        let top = parent.is_none();
        let (kind, main_type, label) = match node {
            None => (TileKind::SmallEntries, "", None),
            Some(node) if top => {
                let fits = tile_width >= 70.0 && tile_height >= 52.0;
                let kind = if node.is_folder {
                    TileKind::Folder { open: false }
                } else {
                    TileKind::File
                };
                (kind, node.main_type, label(fits))
            }
            Some(node) if node.is_folder => {
                let fits = tile_width >= 60.0 && tile_height >= 40.0;
                (
                    TileKind::Folder { open: false },
                    node.main_type,
                    label(fits),
                )
            }
            Some(node) => {
                let fits = tile_width >= 50.0 && tile_height >= 20.0;
                (TileKind::File, node.main_type, label(fits))
            }
        };
        let size_label = node
            .filter(|_| top && label.is_some())
            .map(|node| SharedString::from(format_bytes(node.logical_bytes)));
        let (padding, header) = match (top, label.is_some() && kind != TileKind::File) {
            (true, true) => (TOP_PADDING, TOP_HEADER),
            (true, false) => (TOP_PADDING, TOP_PADDING),
            (false, true) => (LABELLED_PADDING, HEADER),
            (false, false) => (FOLDER_PADDING, FOLDER_PADDING),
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
            size_label,
        });
        let Some(node) = node.filter(|node| node.is_folder) else {
            continue;
        };
        let inner = (
            tile_x + padding,
            tile_y + header,
            tile_width - 2.0 * padding - 1.0,
            tile_height - header - padding - 1.0,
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
    // Top-level boxes sit apart with round corners; nested ones leave a 1 px seam.
    let tile_bounds = |tile: &Tile| {
        let (inset, trim) = if tile.parent.is_none() {
            (TOP_GAP / 2.0, TOP_GAP)
        } else {
            (0.0, 1.0)
        };
        Bounds::new(
            bounds.origin + point(px(tile.x + inset), px(tile.y + inset)),
            size(
                px((tile.width - trim).max(1.0)),
                px((tile.height - trim).max(1.0)),
            ),
        )
    };
    let radius = |tile: &Tile| {
        let largest = if tile.parent.is_none() {
            TOP_RADIUS
        } else {
            NESTED_RADIUS
        };
        super::corner(tile.width, tile.height, largest)
    };
    let hairline = Hsla {
        a: 0.06,
        ..on_type_color()
    };
    let found = layout
        .search
        .as_ref()
        .filter(|(query, _)| !query.is_empty())
        .map(|(_, found)| found);
    for (index, tile) in layout.tiles.iter().enumerate() {
        // Top-level boxes are the palest; open folders are paler than the files inside.
        let lift = match (tile.parent.is_none(), tile.kind) {
            (true, _) => 0.7,
            (false, TileKind::Folder { open: true }) => 0.5,
            _ => 0.15,
        };
        let mut fill = if tile.kind == TileKind::SmallEntries {
            rgb(SMALL_ENTRIES_FILL).into()
        } else {
            tint(type_color(tile.main_type), lift)
        };
        // While searching, boxes that don't match fade back so the matches stand out.
        if found.is_some_and(|found| !found[index])
            && !matches!(tile.kind, TileKind::Folder { open: true })
        {
            fill = tint(fill, 0.7);
        }
        window.paint_quad(quad(
            tile_bounds(tile),
            Corners::all(px(radius(tile))),
            fill,
            Edges::all(px(1.0)),
            hairline,
            BorderStyle::Solid,
        ));
    }

    let font = gpui_kit::Font {
        family: ui::MAP_FONT.into(),
        ..window.text_style().font()
    };
    let bold = gpui_kit::Font {
        weight: FontWeight::SEMIBOLD,
        ..font.clone()
    };
    let mut draw = |text: &SharedString,
                    font: &gpui_kit::Font,
                    color: Hsla,
                    font_size: f32,
                    origin: Point<Pixels>,
                    clip: Bounds<Pixels>,
                    window: &mut Window| {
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
            .shape_line(text.clone(), px(font_size), &[run], None);
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            let _ = line.paint(
                origin,
                px(font_size + 4.0),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        });
    };
    for tile in &layout.tiles {
        let Some(text) = &tile.label else {
            continue;
        };
        let clip = tile_bounds(tile);
        if tile.parent.is_none() {
            let inner = Bounds::new(
                clip.origin + point(px(TOP_PADDING), px(0.0)),
                size(clip.size.width - px(2.0 * TOP_PADDING), clip.size.height),
            );
            let origin = clip.origin + point(px(TOP_PADDING), px(TOP_PADDING - 2.0));
            draw(
                text,
                &bold,
                on_type_color(),
                NAME_SIZE,
                origin,
                inner,
                window,
            );
            if let Some(bytes) = &tile.size_label {
                let origin = origin + point(px(0.0), px(NAME_SIZE + 6.0));
                draw(
                    bytes,
                    &font,
                    rgb(0x4b4b55).into(),
                    SIZE_SIZE,
                    origin,
                    inner,
                    window,
                );
            }
        } else {
            let origin = clip.origin + point(px(LABEL_INSET.0), px(LABEL_INSET.1));
            draw(
                text,
                &font,
                on_type_color(),
                LABEL_SIZE,
                origin,
                clip,
                window,
            );
        }
    }

    let ring = |tile: &Tile, color: Hsla, width: f32| {
        let inner = tile_bounds(tile);
        quad(
            Bounds::new(
                inner.origin - point(px(width - 1.0), px(width - 1.0)),
                size(
                    inner.size.width + px(2.0 * (width - 1.0)),
                    inner.size.height + px(2.0 * (width - 1.0)),
                ),
            ),
            Corners::all(px(radius(tile) + width - 1.0)),
            gpui_kit::transparent_black(),
            Edges::all(px(width)),
            color,
            BorderStyle::Solid,
        )
    };
    let accent: Hsla = rgb(RING).into();
    if let Some(found) = found {
        for (tile, _) in layout.tiles.iter().zip(found).filter(|(_, found)| **found) {
            window.paint_quad(ring(tile, accent, 1.5));
        }
    }
    let selected = highlight.selected_child.and_then(|child| {
        layout
            .tiles
            .iter()
            .find(|tile| tile.parent.is_none() && tile.child as usize == child)
    });
    if let Some(tile) = selected {
        window.paint_quad(ring(tile, accent, 2.0));
    }
    if let Some(tile) = highlight
        .hovered_tile
        .and_then(|index| layout.tiles.get(index as usize))
    {
        let phase = FLOW_START.elapsed().as_secs_f32() / ui::RAINBOW_FLOW_SECONDS;
        paint_rainbow_ring(tile_bounds(tile), radius(tile), -phase, window);
        // Keep painting while hovered so the colours flow around the box.
        window.request_animation_frame();
    }
}

/// When the hover ring's colours started flowing; only the phase matters.
static FLOW_START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// A 2 px rainbow around `tile`, its colours shifted by `phase`. GPUI borders take one
/// colour, so each straight edge is a gradient strip and each corner a one-colour arc.
fn paint_rainbow_ring(tile: Bounds<Pixels>, radius: f32, phase: f32, window: &mut Window) {
    const WIDTH: f32 = 2.0;
    let outer = Bounds::new(
        tile.origin - point(px(1.0), px(1.0)),
        size(tile.size.width + px(2.0), tile.size.height + px(2.0)),
    );
    let (x, y) = (outer.origin.x, outer.origin.y);
    let (width, height) = (outer.size.width, outer.size.height);
    let radius = (radius + 1.0)
        .min(f32::from(width) / 2.0)
        .min(f32::from(height) / 2.0);
    let corner = px(radius.max(WIDTH));
    let at = |offset: f32| ui::rainbow_at(phase + offset);
    // Corners clockwise from top left, at a quarter of the loop each.
    let corners = [
        (point(x, y), 0.0),
        (point(x + width - corner, y), 0.25),
        (point(x + width - corner, y + height - corner), 0.5),
        (point(x, y + height - corner), 0.75),
    ];
    for (index, (origin, offset)) in corners.into_iter().enumerate() {
        let round = px(radius);
        let none = px(0.0);
        let line = px(WIDTH);
        let (corners, edges) = match index {
            0 => (
                Corners {
                    top_left: round,
                    top_right: none,
                    bottom_right: none,
                    bottom_left: none,
                },
                Edges {
                    top: line,
                    right: none,
                    bottom: none,
                    left: line,
                },
            ),
            1 => (
                Corners {
                    top_left: none,
                    top_right: round,
                    bottom_right: none,
                    bottom_left: none,
                },
                Edges {
                    top: line,
                    right: line,
                    bottom: none,
                    left: none,
                },
            ),
            2 => (
                Corners {
                    top_left: none,
                    top_right: none,
                    bottom_right: round,
                    bottom_left: none,
                },
                Edges {
                    top: none,
                    right: line,
                    bottom: line,
                    left: none,
                },
            ),
            _ => (
                Corners {
                    top_left: none,
                    top_right: none,
                    bottom_right: none,
                    bottom_left: round,
                },
                Edges {
                    top: none,
                    right: none,
                    bottom: line,
                    left: line,
                },
            ),
        };
        window.paint_quad(quad(
            Bounds::new(origin, size(corner, corner)),
            corners,
            gpui_kit::transparent_black(),
            edges,
            at(offset),
            BorderStyle::Solid,
        ));
    }
    // Straight edges between the corners, each a gradient between its corners' colours.
    let strips = [
        (
            Bounds::new(point(x + corner, y), size(width - corner * 2.0, px(WIDTH))),
            90.0,
            0.0,
        ),
        (
            Bounds::new(
                point(x + width - px(WIDTH), y + corner),
                size(px(WIDTH), height - corner * 2.0),
            ),
            180.0,
            0.25,
        ),
        (
            Bounds::new(
                point(x + corner, y + height - px(WIDTH)),
                size(width - corner * 2.0, px(WIDTH)),
            ),
            270.0,
            0.5,
        ),
        (
            Bounds::new(point(x, y + corner), size(px(WIDTH), height - corner * 2.0)),
            0.0,
            0.75,
        ),
    ];
    for (bounds, angle, offset) in strips {
        if bounds.size.width <= px(0.0) || bounds.size.height <= px(0.0) {
            continue;
        }
        window.paint_quad(quad(
            bounds,
            Corners::default(),
            linear_gradient(
                angle,
                linear_color_stop(at(offset), 0.0),
                linear_color_stop(at(offset + 0.25), 1.0),
            ),
            Edges::default(),
            gpui_kit::transparent_black(),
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
