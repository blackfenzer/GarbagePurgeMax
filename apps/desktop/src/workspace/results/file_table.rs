use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, img,
    linear_color_stop, linear_gradient, px, relative, rgb,
};
use scan_engine::FileRecord;
use scan_store::{DuplicateEvidence, FileSort};

use super::super::review::date;
use super::super::scan::format_bytes;

struct FileRow {
    name: SharedString,
    /// The file-type icon's asset path.
    icon: &'static str,
    search_path: String,
    finding: &'static str,
    size: SharedString,
    /// The file's logical size as a fraction of everything the scan indexed.
    share: f32,
    kind: &'static str,
    modified: SharedString,
    created: SharedString,
    location: SharedString,
}

/// A column the user can show or hide from the Columns menu. Name is always shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum FileColumn {
    Name,
    Size,
    Share,
    Kind,
    Modified,
    Created,
    Location,
    Finding,
}

impl FileColumn {
    pub(in crate::workspace) const ALL: [Self; 8] = [
        Self::Name,
        Self::Size,
        Self::Share,
        Self::Kind,
        Self::Modified,
        Self::Created,
        Self::Location,
        Self::Finding,
    ];
    /// What a first launch shows: enough to find big, old files without scrolling sideways.
    pub(in crate::workspace) const DEFAULT: [Self; 5] = [
        Self::Name,
        Self::Size,
        Self::Share,
        Self::Kind,
        Self::Modified,
    ];

    pub(in crate::workspace) fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Size => "Size",
            Self::Share => "Share of scan",
            Self::Kind => "Kind",
            Self::Modified => "Modified",
            Self::Created => "Created",
            Self::Location => "Location",
            Self::Finding => "Finding",
        }
    }

    /// The column's saved name in preferences.
    pub(in crate::workspace) fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Size => "size",
            Self::Share => "share",
            Self::Kind => "kind",
            Self::Modified => "modified",
            Self::Created => "created",
            Self::Location => "location",
            Self::Finding => "finding",
        }
    }

    /// The store order a header click asks for, given the table's new sort state. The table
    /// cycles Default → Descending → Ascending; Default is the app's Largest first.
    fn store_sort(self, sort: ColumnSort) -> Option<FileSort> {
        Some(match (self, sort) {
            (Self::Name | Self::Size | Self::Modified, ColumnSort::Default) => FileSort::Largest,
            (Self::Name, _) => FileSort::Name,
            (Self::Size, ColumnSort::Descending) => FileSort::Largest,
            (Self::Size, ColumnSort::Ascending) => FileSort::Smallest,
            (Self::Modified, ColumnSort::Descending) => FileSort::Newest,
            (Self::Modified, ColumnSort::Ascending) => FileSort::Oldest,
            _ => return None,
        })
    }

    /// The header arrow for the current store order, so it survives a column refresh.
    fn header_sort(self, current: FileSort) -> ColumnSort {
        match (self, current) {
            (Self::Name, FileSort::Name) | (Self::Size, FileSort::Smallest) => {
                ColumnSort::Ascending
            }
            (Self::Modified, FileSort::Newest) => ColumnSort::Descending,
            (Self::Modified, FileSort::Oldest) => ColumnSort::Ascending,
            _ => ColumnSort::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum RowAction {
    Inspect,
    Trash,
}

/// Runs a row button's action for the file at a source index.
pub(super) type RowActions = Rc<dyn Fn(RowAction, usize, &mut Window, &mut App)>;
/// Asks the store for a new order after a header click.
pub(super) type SortAction = Rc<dyn Fn(FileSort, &mut Window, &mut App)>;

pub(super) struct FileRows {
    files: Vec<FileRow>,
    matches: Vec<usize>,
    /// Saved scans get Details and Move to Trash buttons in a last column.
    actions: Option<RowActions>,
    /// The visible columns, in `FileColumn::ALL` order.
    columns: Vec<FileColumn>,
    /// The store order the rows arrived in; headers sort through `on_sort` when set.
    sort: FileSort,
    on_sort: Option<SortAction>,
}

impl FileRows {
    pub(super) fn from_files(
        records: &[FileRecord],
        large_file_threshold: u64,
        total_bytes: u64,
        query: &str,
        evidence: Option<&HashMap<PathBuf, DuplicateEvidence>>,
    ) -> Self {
        let files = records
            .iter()
            .map(|file| {
                let name = file.path.file_name().unwrap_or(file.path.as_os_str());
                let finding = if evidence.is_some_and(|evidence| evidence.contains_key(&file.path))
                {
                    "Exact duplicate"
                } else if file.logical_bytes >= large_file_threshold {
                    "Large file"
                } else {
                    "—"
                };
                FileRow {
                    icon: crate::file_icons::icon_path(name, false),
                    name: name.to_string_lossy().into_owned().into(),
                    search_path: file.path.to_string_lossy().to_ascii_lowercase(),
                    finding,
                    size: format_bytes(file.logical_bytes).into(),
                    share: if total_bytes == 0 {
                        0.0
                    } else {
                        (file.logical_bytes as f64 / total_bytes as f64) as f32
                    },
                    kind: scan_engine::file_type(&file.path),
                    modified: date(file.modified).into(),
                    created: date(file.created).into(),
                    location: file
                        .path
                        .parent()
                        .map(|parent| parent.display().to_string())
                        .unwrap_or_default()
                        .into(),
                }
            })
            .collect();
        let mut rows = Self {
            files,
            matches: Vec::new(),
            actions: None,
            columns: FileColumn::DEFAULT.to_vec(),
            sort: FileSort::Largest,
            on_sort: None,
        };
        rows.filter(query);
        rows
    }

    pub(super) fn with_actions(mut self, actions: RowActions) -> Self {
        self.actions = Some(actions);
        self
    }

    /// Keeps the previous rows' columns and header sorting, for a new page of the same table.
    pub(super) fn with_view_of(mut self, previous: &Self) -> Self {
        self.columns = previous.columns.clone();
        self.sort = previous.sort;
        self.on_sort = previous.on_sort.clone();
        self
    }

    pub(super) fn set_sort(&mut self, sort: FileSort, on_sort: SortAction) {
        self.sort = sort;
        self.on_sort = Some(on_sort);
    }

    pub(super) fn columns(&self) -> &[FileColumn] {
        &self.columns
    }

    /// Shows the given columns in `FileColumn::ALL` order; Name is always kept.
    pub(super) fn set_columns(&mut self, shown: &[FileColumn]) {
        self.columns = FileColumn::ALL
            .into_iter()
            .filter(|column| *column == FileColumn::Name || shown.contains(column))
            .collect();
    }

    pub(super) fn counts(&self) -> (usize, usize) {
        (self.matches.len(), self.files.len())
    }

    pub(super) fn source_index(&self, visible_row: usize) -> Option<usize> {
        self.matches.get(visible_row).copied()
    }

    pub(super) fn filter(&mut self, query: &str) {
        let query = query.to_ascii_lowercase();
        self.matches.clear();
        self.matches.extend(
            self.files
                .iter()
                .enumerate()
                .filter_map(|(index, file)| file.search_path.contains(&query).then_some(index)),
        );
    }

    fn cell_text(&self, row: usize, column: FileColumn) -> SharedString {
        let file = &self.files[self.matches[row]];
        match column {
            FileColumn::Name => file.name.clone(),
            FileColumn::Size => file.size.clone(),
            FileColumn::Share => share_label(file.share).into(),
            FileColumn::Kind => file.kind.into(),
            FileColumn::Modified => file.modified.clone(),
            FileColumn::Created => file.created.clone(),
            FileColumn::Location => file.location.clone(),
            FileColumn::Finding => file.finding.into(),
        }
    }
}

impl TableDelegate for FileRows {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len() + usize::from(self.actions.is_some())
    }

    fn rows_count(&self, _: &App) -> usize {
        self.matches.len()
    }

    fn column(&self, column: usize, _: &App) -> Column {
        let Some(&kind) = self.columns.get(column) else {
            return Column::new("actions", "").width(px(76.)).resizable(false);
        };
        let header = Column::new(kind.key(), kind.label());
        let header = match kind {
            FileColumn::Name => header.width(px(260.)),
            FileColumn::Size => header.width(px(92.)).text_right(),
            FileColumn::Share | FileColumn::Kind => header.width(px(150.)),
            FileColumn::Modified | FileColumn::Created | FileColumn::Finding => {
                header.width(px(120.))
            }
            FileColumn::Location => header.width(px(320.)),
        };
        // Only saved scans re-sort in the store; the live preview is already largest first.
        if self.on_sort.is_some() && kind.store_sort(ColumnSort::Descending).is_some() {
            header.sort(kind.header_sort(self.sort))
        } else {
            header
        }
    }

    fn perform_sort(
        &mut self,
        column: usize,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let (Some(kind), Some(on_sort)) = (self.columns.get(column), self.on_sort.clone()) else {
            return;
        };
        if let Some(order) = kind.store_sort(sort) {
            self.sort = order;
            on_sort(order, window, cx);
        }
    }

    fn render_td(
        &mut self,
        row: usize,
        column: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(&kind) = self.columns.get(column) else {
            let (Some(actions), Some(&source)) = (&self.actions, self.matches.get(row)) else {
                return div().into_any_element();
            };
            let button = |action: RowAction, icon: IconName, tooltip: &'static str| {
                let actions = Rc::clone(actions);
                Button::new((
                    if action == RowAction::Trash {
                        "file-row-trash"
                    } else {
                        "file-row-inspect"
                    },
                    row,
                ))
                .ghost()
                .xsmall()
                .icon(Icon::new(icon))
                .tooltip(tooltip)
                .on_click(move |_, window, cx| {
                    // Keep the click from also selecting the row underneath.
                    cx.stop_propagation();
                    actions(action, source, window, cx);
                })
            };
            return div()
                .flex()
                .items_center()
                .gap_1()
                .child(button(RowAction::Inspect, IconName::Info, "Details"))
                .child(button(RowAction::Trash, IconName::Trash, "Move to Trash"))
                .into_any_element();
        };
        let theme = cx.theme();
        if kind == FileColumn::Share {
            let share = self.files[self.matches[row]].share;
            return div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .h(px(6.))
                        .rounded_full()
                        .bg(theme.muted)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                // Small files still show a sliver, so the bar reads as a bar.
                                .w(relative(share.clamp(0.02, 1.0)))
                                .bg(linear_gradient(
                                    90.,
                                    linear_color_stop(rgb(0x6e8bff), 0.),
                                    linear_color_stop(rgb(0xff6fb5), 1.),
                                )),
                        ),
                )
                .child(
                    div()
                        .w(px(44.))
                        .text_right()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(share_label(share)),
                )
                .into_any_element();
        }
        let icon = (kind == FileColumn::Name)
            .then(|| self.matches.get(row).map(|&index| self.files[index].icon))
            .flatten();
        let muted = !matches!(kind, FileColumn::Name | FileColumn::Size);
        div()
            .flex()
            .items_center()
            .gap_2()
            .min_w(px(0.0))
            .when(muted, |cell| cell.text_color(theme.muted_foreground))
            .children(icon.map(|icon| img(icon).size(px(16.0)).flex_none()))
            .child(
                div()
                    .min_w(px(0.0))
                    .text_ellipsis()
                    .child(self.cell_text(row, kind)),
            )
            .into_any_element()
    }

    fn cell_label(&self, row: usize, column: usize, _: &App) -> Option<SharedString> {
        let kind = self.columns.get(column)?;
        Some(self.cell_text(row, *kind))
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let message = if self.files.is_empty() {
            "No files found"
        } else {
            "No matching files"
        };
        div()
            .p_4()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(message)
    }
}

fn share_label(share: f32) -> String {
    let percent = share * 100.0;
    if percent > 0.0 && percent < 0.1 {
        "<0.1%".into()
    } else {
        format!("{percent:.1}%")
    }
}

#[cfg(test)]
mod tests {
    use super::{FileColumn, FileRows};
    use gpui_kit::component::table::ColumnSort;
    use scan_engine::FileRecord;
    use scan_store::FileSort;

    #[test]
    fn search_preserves_source_indices_and_matches_folders_case_insensitively() {
        let files: Vec<FileRecord> = [
            "/Example/Archives/studio-backup.zip",
            "/Example/Design/coast-export.png",
            "/Example/Downloads/coast-export-copy.png",
        ]
        .into_iter()
        .map(|path| FileRecord {
            path: path.into(),
            logical_bytes: 1,
            created: None,
            modified: None,
            read_only: false,
        })
        .collect();
        let mut rows = FileRows::from_files(&files, u64::MAX, 3, "", None);
        rows.filter("DOWNLOADS");
        assert_eq!(rows.matches, [2]);
        assert_eq!(
            rows.cell_text(0, FileColumn::Name).as_ref(),
            "coast-export-copy.png"
        );
        assert_eq!(rows.cell_text(0, FileColumn::Share).as_ref(), "33.3%");
        rows.filter("COAST");
        assert_eq!(rows.matches, [1, 2]);
        rows.filter("%");
        assert!(rows.matches.is_empty());
        rows.filter("");
        assert_eq!(rows.matches, [0, 1, 2]);
    }

    #[test]
    fn columns_keep_name_and_header_clicks_map_to_store_orders() {
        let mut rows = FileRows::from_files(&[], 0, 0, "", None);
        rows.set_columns(&[FileColumn::Created, FileColumn::Size]);
        assert_eq!(
            rows.columns(),
            [FileColumn::Name, FileColumn::Size, FileColumn::Created]
        );
        assert_eq!(
            FileColumn::Modified.store_sort(ColumnSort::Ascending),
            Some(FileSort::Oldest)
        );
        assert_eq!(
            FileColumn::Size.store_sort(ColumnSort::Default),
            Some(FileSort::Largest)
        );
        assert_eq!(FileColumn::Created.store_sort(ColumnSort::Ascending), None);
        assert_eq!(
            FileColumn::Size.header_sort(FileSort::Smallest),
            ColumnSort::Ascending
        );
    }
}
