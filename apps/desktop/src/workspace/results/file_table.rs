//! The Files table's rows and columns: display text prepared once per page, so drawing a
//! row is only layout. The table itself is drawn in `results.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::SharedString;
use scan_engine::FileRecord;
use scan_store::{DuplicateEvidence, FileSort};

use super::super::review::date;
use super::super::scan::format_bytes;

pub(super) struct FileRow {
    pub name: SharedString,
    /// The file-type icon's asset path.
    pub icon: &'static str,
    /// The folder holding the file from the scan root's name down, shown under its name.
    pub folder: SharedString,
    /// The full path of the folder holding the file.
    pub location: SharedString,
    search_path: String,
    pub finding: &'static str,
    pub size: SharedString,
    /// The file's logical size as a fraction of everything the scan indexed.
    pub share: f32,
    pub kind: &'static str,
    pub modified: SharedString,
    pub created: SharedString,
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

    /// The column's width in pixels; Name also takes any spare room.
    pub(super) fn width(self) -> f32 {
        match self {
            Self::Name => 280.,
            Self::Size => 96.,
            Self::Share => 170.,
            Self::Kind => 130.,
            Self::Modified | Self::Created | Self::Finding => 112.,
            Self::Location => 280.,
        }
    }

    /// The store order a header click asks for, given the current one: the first click
    /// sorts the column its natural way, the next flips it. `None` for unsortable columns.
    pub(super) fn next_sort(self, current: FileSort) -> Option<FileSort> {
        Some(match (self, current) {
            (Self::Name, FileSort::Name) | (Self::Size, FileSort::Smallest) => FileSort::Largest,
            (Self::Name, _) => FileSort::Name,
            (Self::Size, FileSort::Largest) => FileSort::Smallest,
            (Self::Size, _) => FileSort::Largest,
            (Self::Modified, FileSort::Newest) => FileSort::Oldest,
            (Self::Modified, _) => FileSort::Newest,
            _ => return None,
        })
    }

    /// The header arrow for the current store order.
    pub(super) fn arrow(self, current: FileSort) -> Option<&'static str> {
        match (self, current) {
            (Self::Name, FileSort::Name)
            | (Self::Size, FileSort::Smallest)
            | (Self::Modified, FileSort::Oldest) => Some("↑"),
            (Self::Size, FileSort::Largest) | (Self::Modified, FileSort::Newest) => Some("↓"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::workspace) enum RowAction {
    /// Opens the file details dialog.
    Inspect,
    Trash,
}

pub(super) struct FileRows {
    pub files: Vec<FileRow>,
    /// Positions in `files` that match the live preview's search, in order.
    pub matches: Vec<usize>,
}

impl FileRows {
    pub(super) fn from_files(
        root: &Path,
        records: &[FileRecord],
        large_file_threshold: u64,
        total_bytes: u64,
        query: &str,
        evidence: Option<&HashMap<PathBuf, DuplicateEvidence>>,
    ) -> Self {
        // "you/Movies" rather than the whole path: the scan root's parent is common to all.
        let above_root = root.parent().unwrap_or(root);
        let files = records
            .iter()
            .map(|file| {
                let parent = file.path.parent().unwrap_or(Path::new(""));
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
                    folder: parent
                        .strip_prefix(above_root)
                        .unwrap_or(parent)
                        .display()
                        .to_string()
                        .into(),
                    location: parent.display().to_string().into(),
                }
            })
            .collect();
        let mut rows = Self {
            files,
            matches: Vec::new(),
        };
        rows.filter(query);
        rows
    }

    pub(super) fn empty() -> Self {
        Self::from_files(Path::new(""), &[], 0, 0, "", None)
    }

    /// Keeps the rows whose path contains `query`, case-insensitively.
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

    /// The text a plain cell shows; Name and Share draw more than text.
    pub(super) fn cell_text(&self, source: usize, column: FileColumn) -> SharedString {
        let file = &self.files[source];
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

/// Shows the given columns in `FileColumn::ALL` order; Name is always kept.
pub(super) fn visible_columns(shown: &[FileColumn]) -> Vec<FileColumn> {
    FileColumn::ALL
        .into_iter()
        .filter(|column| *column == FileColumn::Name || shown.contains(column))
        .collect()
}

pub(super) fn share_label(share: f32) -> String {
    let percent = share * 100.0;
    if percent > 0.0 && percent < 0.1 {
        "<0.1%".into()
    } else {
        format!("{percent:.1}%")
    }
}

#[cfg(test)]
mod tests {
    use super::{FileColumn, FileRows, visible_columns};
    use scan_engine::FileRecord;
    use scan_store::FileSort;
    use std::path::Path;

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
        let mut rows = FileRows::from_files(Path::new("/Example"), &files, u64::MAX, 3, "", None);
        rows.filter("DOWNLOADS");
        assert_eq!(rows.matches, [2]);
        assert_eq!(
            rows.cell_text(2, FileColumn::Name).as_ref(),
            "coast-export-copy.png"
        );
        assert_eq!(rows.cell_text(2, FileColumn::Share).as_ref(), "33.3%");
        assert_eq!(
            rows.files[2].folder.as_ref(),
            Path::new("Example/Downloads").to_str().unwrap()
        );
        rows.filter("COAST");
        assert_eq!(rows.matches, [1, 2]);
        rows.filter("%");
        assert!(rows.matches.is_empty());
        rows.filter("");
        assert_eq!(rows.matches, [0, 1, 2]);
    }

    #[test]
    fn columns_keep_name_and_header_clicks_flip_store_orders() {
        assert_eq!(
            visible_columns(&[FileColumn::Created, FileColumn::Size]),
            [FileColumn::Name, FileColumn::Size, FileColumn::Created]
        );
        let size = FileColumn::Size;
        assert_eq!(size.next_sort(FileSort::Name), Some(FileSort::Largest));
        assert_eq!(size.next_sort(FileSort::Largest), Some(FileSort::Smallest));
        assert_eq!(size.arrow(FileSort::Smallest), Some("↑"));
        let modified = FileColumn::Modified;
        assert_eq!(
            modified.next_sort(FileSort::Largest),
            Some(FileSort::Newest)
        );
        assert_eq!(modified.next_sort(FileSort::Newest), Some(FileSort::Oldest));
        assert_eq!(
            FileColumn::Name.next_sort(FileSort::Name),
            Some(FileSort::Largest)
        );
        assert_eq!(FileColumn::Created.next_sort(FileSort::Largest), None);
        assert_eq!(FileColumn::Kind.arrow(FileSort::Largest), None);
    }
}
