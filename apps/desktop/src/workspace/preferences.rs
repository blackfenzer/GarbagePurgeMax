//! Scan and analysis preferences, saved as `key=value` lines beside the scan database.

use std::fs;
use std::thread;

use scan_engine::{DEFAULT_IMAGE_WORKERS, DEFAULT_SCAN_THREADS, ScanScope};

use super::results::FileColumn;
use super::storage;

const FILE_NAME: &str = "preferences";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Preferences {
    /// Threads that decode images for the similar-image check.
    pub analysis_workers: usize,
    /// Threads that list folders while scanning.
    pub scan_threads: usize,
    /// Skip project dependencies and build output in broad scans.
    pub smart_scope: bool,
    /// Start duplicate and similar-image analysis as soon as indexing is saved.
    pub auto_analyze: bool,
    /// The terms version last accepted; 0 until the first-run terms are accepted.
    pub terms_accepted: u32,
    /// The file table's shown columns, one bit per `FileColumn::ALL` position.
    pub file_columns: u16,
    /// Lets `clinical-mcp` reach the app over its local remote. Off until turned on.
    pub claude_remote: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            analysis_workers: DEFAULT_IMAGE_WORKERS,
            scan_threads: DEFAULT_SCAN_THREADS.min(max_workers()),
            smart_scope: true,
            auto_analyze: true,
            terms_accepted: 0,
            file_columns: columns_mask(&FileColumn::DEFAULT),
            claude_remote: false,
        }
    }
}

impl Preferences {
    /// The saved preferences, with defaults for anything missing or unreadable.
    pub(super) fn load() -> Self {
        let mut preferences = Self::default();
        let Ok(text) = storage::database_path()
            .and_then(|database| fs::read_to_string(database.with_file_name(FILE_NAME)))
        else {
            return preferences;
        };
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match (key.trim(), value.trim()) {
                ("analysis_workers", workers) => {
                    if let Ok(workers) = workers.parse::<usize>() {
                        preferences.analysis_workers = workers.clamp(1, max_workers());
                    }
                }
                ("scan_threads", threads) => {
                    if let Ok(threads) = threads.parse::<usize>() {
                        preferences.scan_threads = threads.clamp(1, max_workers());
                    }
                }
                ("smart_scope", flag) => preferences.smart_scope = flag != "0",
                ("auto_analyze", flag) => preferences.auto_analyze = flag != "0",
                ("claude_remote", flag) => preferences.claude_remote = flag == "1",
                ("file_columns", mask) => {
                    if let Ok(mask) = mask.parse() {
                        preferences.file_columns = mask;
                    }
                }
                ("terms_accepted", version) => {
                    preferences.terms_accepted = version.parse().unwrap_or(0);
                }
                _ => {}
            }
        }
        preferences
    }

    pub(super) fn save(&self) {
        let text = format!(
            "analysis_workers={}\nscan_threads={}\nsmart_scope={}\nauto_analyze={}\nterms_accepted={}\nfile_columns={}\nclaude_remote={}\n",
            self.analysis_workers,
            self.scan_threads,
            u8::from(self.smart_scope),
            u8::from(self.auto_analyze),
            self.terms_accepted,
            self.file_columns,
            u8::from(self.claude_remote)
        );
        let saved = storage::database_path().and_then(|database| {
            fs::create_dir_all(
                database
                    .parent()
                    .expect("database has an app data directory"),
            )?;
            fs::write(database.with_file_name(FILE_NAME), text)
        });
        if let Err(error) = saved {
            log::warn!("Could not save preferences: {error}");
        }
    }

    pub(super) fn file_columns(&self) -> Vec<FileColumn> {
        FileColumn::ALL
            .into_iter()
            .enumerate()
            .filter(|(bit, _)| self.file_columns & (1 << bit) != 0)
            .map(|(_, column)| column)
            .collect()
    }

    pub(super) fn scope(&self) -> ScanScope {
        if self.smart_scope {
            ScanScope::Smart
        } else {
            ScanScope::Everything
        }
    }
}

/// The most analysis workers worth offering: one per CPU core.
pub(super) fn max_workers() -> usize {
    thread::available_parallelism().map_or(1, usize::from)
}

pub(super) fn columns_mask(columns: &[FileColumn]) -> u16 {
    FileColumn::ALL
        .into_iter()
        .enumerate()
        .filter(|(_, column)| columns.contains(column))
        .fold(0, |mask, (bit, _)| mask | (1 << bit))
}
