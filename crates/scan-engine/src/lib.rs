use std::fs::{self, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime};

mod app_cache;
mod cleanup_candidates;
mod duplicates;
mod file_types;
mod file_version;
mod hash_cache;
mod risk;
mod scan_scope;
mod similar_images;
mod system_files;
mod volume_space;

pub use cleanup_candidates::{CleanupCandidate, CleanupKind, OLD_DOWNLOAD_DAYS, cleanup_candidate};
pub use duplicates::{
    DuplicateAnalysis, DuplicateGroup, verify_duplicate_group, verify_duplicate_group_cached,
};
pub use file_types::{FILE_TYPES, OTHER_FILE_TYPE, file_type};
pub use hash_cache::{HashCache, HashStage};
pub use risk::{RiskAssessment, RiskTier, assess_risk};
pub use scan_scope::{
    GameInstalls, ScanScope, analysis_exemption, inside_git_project, is_cloud_placeholder,
    project_internals, regenerable_cache,
};
pub use similar_images::{
    DEFAULT_IMAGE_WORKERS, SIMILAR_IMAGE_DISTANCE, SimilarImage, SimilarImageAnalysis,
    SimilarImageGroup, difference_hash, find_similar_images, find_similar_images_with,
    image_preview, is_hashable_image,
};
pub use system_files::{SystemFile, SystemFileKind, system_file};
pub use volume_space::{VolumeSpace, volume_space};

#[derive(Clone, Debug)]
pub struct FileRecord {
    pub path: PathBuf,
    pub logical_bytes: u64,
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub read_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryRecord {
    pub path: PathBuf,
    /// None means the directory could not be read. Excluded entries still count as contents.
    pub empty: Option<bool>,
}

#[derive(Debug)]
pub enum ScanEntry {
    File(FileRecord),
    Directory(DirectoryRecord),
    /// A folder a smart scan left unindexed, with the reason.
    ScopedOut {
        path: PathBuf,
        reason: &'static str,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScanProgress {
    pub files: u64,
    pub directories: u64,
    pub logical_bytes: u64,
    pub skipped: u64,
    pub errors: u64,
}

#[derive(Debug, Default)]
pub struct ScanSummary {
    pub progress: ScanProgress,
    pub cancelled: bool,
    pub first_error: Option<String>,
}

/// Streams regular-file metadata from a directory. Exclusions are relative to `root`.
/// Logical bytes are counted per path, including separate names for hard-linked files.
/// The visitor runs on the caller's thread. Cancellation is checked between entries.
pub fn scan_directory(
    root: &Path,
    exclusions: &[PathBuf],
    cancelled: &AtomicBool,
    mut visit: impl FnMut(ScanProgress, Option<FileRecord>),
) -> io::Result<ScanSummary> {
    scan_entries(root, exclusions, cancelled, |progress, entry| {
        visit(
            progress,
            match entry {
                Some(ScanEntry::File(file)) => Some(file),
                _ => None,
            },
        );
    })
}

/// Streams files and directories. An empty folder is observed directly, never inferred
/// from a filtered or partial traversal. Like file metadata, this is a point-in-time observation.
pub fn scan_entries(
    root: &Path,
    exclusions: &[PathBuf],
    cancelled: &AtomicBool,
    visit: impl FnMut(ScanProgress, Option<ScanEntry>),
) -> io::Result<ScanSummary> {
    scan_entries_with_scope(root, exclusions, ScanScope::Everything, 1, cancelled, visit)
}

/// Threads that list folders when the caller does not choose. Listing mostly waits on the
/// disk, so a few threads help SSDs while a hard disk is no worse off.
pub const DEFAULT_SCAN_THREADS: usize = 4;

/// Like `scan_entries`, but a smart scope leaves regenerable project folders unindexed
/// and reports each one as `ScanEntry::ScopedOut`. `threads` workers (at least one) list
/// folders in parallel while the visitor runs on the caller's thread. A folder's own entry
/// always comes before anything inside it; otherwise the order is not fixed.
pub fn scan_entries_with_scope(
    root: &Path,
    exclusions: &[PathBuf],
    scope: ScanScope,
    threads: usize,
    cancelled: &AtomicBool,
    mut visit: impl FnMut(ScanProgress, Option<ScanEntry>),
) -> io::Result<ScanSummary> {
    let mut summary = ScanSummary::default();
    let skip_project_internals = scope.skips_project_internals(root);
    if cancelled.load(Ordering::Relaxed) {
        summary.cancelled = true;
        return Ok(summary);
    }

    // Strip a trailing separator or `/.` so symlink_metadata checks the root itself.
    let root: PathBuf = root.components().collect();
    let root_metadata = fs::symlink_metadata(&root)?;
    if !root_metadata.is_dir() || is_link(&root_metadata) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a directory that is not a symbolic link or reparse point",
        ));
    }

    let walk = Walk {
        root: &root,
        exclusions,
        skip_project_internals,
        cancelled,
        stop: AtomicBool::new(false),
        queue: Mutex::new(Queue {
            waiting: vec![root.clone()],
            busy: 0,
        }),
        ready: Condvar::new(),
    };
    // Bounded, so listing cannot run far ahead of a slow visitor and fill memory.
    let (sender, batches) = mpsc::sync_channel::<Vec<Found>>(64);
    thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            let sender = sender.clone();
            let walk = &walk;
            scope.spawn(move || walk.work(&sender));
        }
        drop(sender);
        let mut outcome = Ok(());
        'batches: for batch in &batches {
            for found in batch {
                if cancelled.load(Ordering::Relaxed) {
                    break 'batches;
                }
                match found {
                    Found::RootError(error) => {
                        outcome = Err(error);
                        break 'batches;
                    }
                    Found::Error(message) => {
                        summary.record_error(message);
                        visit(summary.progress, None);
                    }
                    Found::Skipped => {
                        summary.progress.skipped += 1;
                        visit(summary.progress, None);
                    }
                    Found::Entry(entry) => {
                        match &entry {
                            ScanEntry::File(file) => {
                                summary.progress.files += 1;
                                summary.progress.logical_bytes = summary
                                    .progress
                                    .logical_bytes
                                    .saturating_add(file.logical_bytes);
                            }
                            ScanEntry::Directory(_) => summary.progress.directories += 1,
                            ScanEntry::ScopedOut { .. } => summary.progress.skipped += 1,
                        }
                        visit(summary.progress, Some(entry));
                    }
                }
            }
        }
        // Release workers waiting for work or blocked on a full channel.
        walk.stop.store(true, Ordering::Relaxed);
        walk.ready.notify_all();
        drop(batches);
        summary.cancelled = cancelled.load(Ordering::Relaxed);
        outcome
    })?;
    Ok(summary)
}

/// What a worker found, in the order the caller applies it.
enum Found {
    Entry(ScanEntry),
    Skipped,
    Error(String),
    /// The chosen folder itself could not be listed.
    RootError(io::Error),
}

/// Shared state of one parallel traversal.
struct Walk<'a> {
    root: &'a Path,
    exclusions: &'a [PathBuf],
    skip_project_internals: bool,
    cancelled: &'a AtomicBool,
    /// Set when the caller stops reading, for any reason.
    stop: AtomicBool,
    queue: Mutex<Queue>,
    ready: Condvar,
}

struct Queue {
    waiting: Vec<PathBuf>,
    /// Folders being listed now, whose subfolders are not queued yet.
    busy: usize,
}

impl Walk<'_> {
    fn work(&self, sender: &mpsc::SyncSender<Vec<Found>>) {
        while let Some(folder) = self.next_folder() {
            let (batch, subfolders) = self.list(&folder);
            // Send the folder before queueing its subfolders, so it reaches the caller first.
            let sent = sender.send(batch).is_ok();
            let mut queue = self.queue.lock().expect("scan queue lock");
            queue.waiting.extend(subfolders);
            queue.busy -= 1;
            drop(queue);
            self.ready.notify_all();
            if !sent {
                return;
            }
        }
    }

    /// The next folder to list, or None once every folder is listed or the scan stops.
    fn next_folder(&self) -> Option<PathBuf> {
        let mut queue = self.queue.lock().expect("scan queue lock");
        loop {
            if self.stop.load(Ordering::Relaxed) || self.cancelled.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(folder) = queue.waiting.pop() {
                queue.busy += 1;
                return Some(folder);
            }
            if queue.busy == 0 {
                return None;
            }
            // A timeout, because cancellation does not wake the condition variable.
            queue = self
                .ready
                .wait_timeout(queue, Duration::from_millis(50))
                .expect("scan queue lock")
                .0;
        }
    }

    /// Lists one folder: its own entry first, then its files and skipped entries. Returns
    /// the subfolders to list next.
    fn list(&self, folder: &Path) -> (Vec<Found>, Vec<PathBuf>) {
        let entries: Vec<io::Result<fs::DirEntry>> = match fs::read_dir(folder) {
            Ok(entries) => entries.collect(),
            Err(error) if folder == self.root => {
                return (vec![Found::RootError(error)], Vec::new());
            }
            Err(error) => {
                let unreadable = Found::Entry(ScanEntry::Directory(DirectoryRecord {
                    path: folder.to_path_buf(),
                    empty: None,
                }));
                let error = Found::Error(format!("{}: {error}", folder.display()));
                return (vec![unreadable, error], Vec::new());
            }
        };
        // Excluded children still count as contents, so a folder holding only them is not empty.
        let empty = match entries.first() {
            None => Some(true),
            Some(Ok(_)) => Some(false),
            Some(Err(_)) => None,
        };
        let mut found = Vec::with_capacity(entries.len() + 1);
        found.push(Found::Entry(ScanEntry::Directory(DirectoryRecord {
            path: folder.to_path_buf(),
            empty,
        })));
        let mut subfolders = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    found.push(Found::Error(format!("{}: {error}", folder.display())));
                    continue;
                }
            };
            let path = entry.path();
            if path
                .strip_prefix(self.root)
                .is_ok_and(|relative| self.exclusions.iter().any(|excluded| excluded == relative))
            {
                found.push(Found::Skipped);
                continue;
            }
            // Never follows links: on Windows it comes from the listing itself.
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) => {
                    found.push(Found::Error(format!("{}: {error}", path.display())));
                    continue;
                }
            };
            if is_link(&metadata) {
                found.push(Found::Skipped);
            } else if metadata.is_dir() {
                match self
                    .skip_project_internals
                    .then(|| project_internals(&path))
                    .flatten()
                {
                    Some(reason) => found.push(Found::Entry(ScanEntry::ScopedOut { path, reason })),
                    None => subfolders.push(path),
                }
            } else if metadata.is_file() {
                found.push(Found::Entry(ScanEntry::File(FileRecord {
                    logical_bytes: metadata.len(),
                    created: metadata.created().ok(),
                    modified: metadata.modified().ok(),
                    read_only: metadata.permissions().readonly(),
                    path,
                })));
            } else {
                found.push(Found::Skipped);
            }
        }
        (found, subfolders)
    }
}

impl ScanSummary {
    fn record_error(&mut self, message: String) {
        self.progress.errors += 1;
        self.first_error.get_or_insert(message);
    }
}

#[cfg(windows)]
fn is_link(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link(metadata: &Metadata) -> bool {
    metadata.is_symlink()
}
