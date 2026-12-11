use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Task};
use scan_engine::FileRecord;
use scan_store::{DuplicateEvidence, FileTypeTotal, SavedScan};

use super::super::{Workspace, storage};
use super::{FileRows, Results};

/// Rows per page. The table virtualizes, so 1,000 rows cost about one screen of drawing;
/// the store query stays a few milliseconds on 100,000-file scans.
pub(super) const PAGE_SIZE: u32 = 1000;
const SEARCH_DELAY: Duration = Duration::from_millis(175);

pub(super) struct SavedResults {
    pub scan: SavedScan,
    pub files: Vec<FileRecord>,
    pub evidence: HashMap<PathBuf, DuplicateEvidence>,
    pub duplicates_only: bool,
    pub offset: u64,
    pub has_next: bool,
    pub loading: bool,
    pub error: Option<String>,
    /// `None` while the totals load; they cover the whole saved scan, not the current page.
    pub file_types: Option<Result<Vec<FileTypeTotal>, String>>,
    pub export_status: Option<String>,
    request: Option<Task<()>>,
    _file_types_request: Task<()>,
}

impl Results {
    pub(in crate::workspace) fn open_saved(
        &mut self,
        scan: SavedScan,
        cx: &mut Context<Workspace>,
    ) {
        let scan_id = scan.id;
        let file_types_request = cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    storage::open()?
                        .file_types(scan_id)
                        .map_err(std::io::Error::other)
                })
                .await
                .map_err(|error| format!("Could not load file types: {error}"));
            let _ = workspace.update(cx, |workspace, cx| {
                if let Some(saved) = &mut workspace.results.saved
                    && saved.scan.id == scan_id
                {
                    saved.file_types = Some(result);
                    cx.notify();
                }
            });
        });
        self.saved = Some(SavedResults {
            scan,
            files: Vec::new(),
            evidence: HashMap::new(),
            duplicates_only: false,
            offset: 0,
            has_next: false,
            loading: true,
            error: None,
            file_types: None,
            export_status: None,
            request: None,
            _file_types_request: file_types_request,
        });
        self.load_page(0, false, cx);
    }

    /// Loads the files from `offset` in place of the rows shown. The old rows stay on screen
    /// until the new ones arrive, so the page keeps its height and scroll position.
    pub(in crate::workspace) fn load_page(
        &mut self,
        offset: u64,
        debounce: bool,
        cx: &mut Context<Workspace>,
    ) {
        self.fetch(offset, debounce, false, cx);
    }

    /// Appends the next page below the rows already shown, keeping the table where it is.
    pub(super) fn load_more(&mut self, cx: &mut Context<Workspace>) {
        let Some(saved) = &self.saved else { return };
        if saved.loading || !saved.has_next {
            return;
        }
        let offset = saved.offset + saved.files.len() as u64;
        self.fetch(offset, false, true, cx);
    }

    fn fetch(&mut self, offset: u64, debounce: bool, append: bool, cx: &mut Context<Workspace>) {
        // Read the controls before borrowing the saved page mutably.
        let Some(saved) = &self.saved else { return };
        let filter = self.file_filter(&saved.scan, saved.duplicates_only, cx);
        let Some(saved) = &mut self.saved else { return };
        saved.request.take();
        if !append {
            saved.offset = offset;
        }
        saved.loading = true;
        saved.error = None;
        let filter = match filter {
            Ok(filter) => filter,
            Err(error) => {
                saved.loading = false;
                saved.error = Some(format!("Could not apply age filter: {error}"));
                self.replace_rows(FileRows::empty(), cx);
                cx.notify();
                return;
            }
        };
        let scan_id = saved.scan.id;
        let executor = cx.background_executor().clone();
        saved.request = Some(cx.spawn(async move |workspace, cx| {
            if debounce {
                executor.timer(SEARCH_DELAY).await;
            }
            let result = cx
                .background_spawn(async move {
                    let store = storage::open()?;
                    let mut files = store
                        .filtered_files(scan_id, &filter, PAGE_SIZE + 1, offset)
                        .map_err(std::io::Error::other)?;
                    let has_next = files.len() > PAGE_SIZE as usize;
                    files.truncate(PAGE_SIZE as usize);
                    let evidence = store
                        .duplicate_evidence(scan_id, &files)
                        .map_err(std::io::Error::other)?;
                    Ok::<_, std::io::Error>((files, evidence, has_next))
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let results = &mut workspace.results;
                let Some(saved) = &mut results.saved else {
                    return;
                };
                saved.loading = false;
                match result {
                    Ok((files, evidence, has_next)) => {
                        saved.has_next = has_next;
                        if append {
                            saved.files.extend(files);
                            saved.evidence.extend(evidence);
                        } else {
                            saved.files = files;
                            saved.evidence = evidence;
                        }
                    }
                    Err(error) => {
                        saved.has_next = false;
                        if !append {
                            saved.files.clear();
                            saved.evidence.clear();
                        }
                        saved.error = Some(format!("Could not load scan files: {error}"));
                    }
                }
                let rows = FileRows::from_files(
                    &saved.scan.root,
                    &saved.files,
                    saved.scan.large_file_threshold,
                    saved.scan.progress.logical_bytes,
                    "",
                    Some(&saved.evidence),
                );
                if append {
                    results.append_rows(rows, cx);
                } else {
                    results.replace_rows(rows, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
