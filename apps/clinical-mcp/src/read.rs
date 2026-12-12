//! Read-only answers from Clinical's scan database: scans, sizes, files, findings and how
//! a folder changed between scans. Nothing here writes to the database or touches a file.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use scan_engine::{CleanupKind, FILE_TYPES, FileRecord, assess_risk, cleanup_candidate, file_type};
use scan_store::{FileFilter, FileSort, SavedScan, ScanStore};
use serde_json::{Value, json};

/// The most rows one answer carries, so a reply stays readable.
pub const MAX_ROWS: u32 = 500;
/// How many saved scans are searched for an id.
const SCAN_LOOKUP: u32 = 1000;

pub type Answer = Result<Value, String>;

/// Opens the scan database in `data_dir`, as the app keeps it.
pub fn open(data_dir: &Path) -> Result<ScanStore, String> {
    let database = data_dir.join("scans.sqlite3");
    if !database.exists() {
        return Err(format!(
            "No scan database at {}: scan a folder in Clinical first",
            database.display()
        ));
    }
    ScanStore::open(&database).map_err(|error| format!("Could not open the scans: {error}"))
}

/// The scan with `id`, or the newest one.
pub fn scan(store: &ScanStore, id: Option<i64>) -> Result<SavedScan, String> {
    let scans = store.scans(SCAN_LOOKUP, 0).map_err(text)?;
    match id {
        Some(id) => scans
            .into_iter()
            .find(|scan| scan.id == id)
            .ok_or_else(|| format!("No saved scan has id {id}; call list_scans")),
        None => scans
            .into_iter()
            .next()
            .ok_or_else(|| "Nothing has been scanned yet".to_string()),
    }
}

pub fn list_scans(store: &ScanStore, limit: u32) -> Answer {
    let scans = store.scans(limit.clamp(1, MAX_ROWS), 0).map_err(text)?;
    Ok(json!({ "scans": scans.iter().map(scan_json).collect::<Vec<_>>() }))
}

/// What a scan holds: totals, types, the biggest folders and files, and its findings.
pub fn overview(store: &ScanStore, id: Option<i64>) -> Answer {
    let scan = scan(store, id)?;
    let mut types = store.file_types(scan.id).map_err(text)?;
    types.sort_by_key(|total| std::cmp::Reverse(total.logical_bytes));
    let root = store.folder_summary(scan.id, &scan.root).map_err(text)?;
    let largest = store
        .filtered_files(
            scan.id,
            &FileFilter {
                sort: FileSort::Largest,
                ..FileFilter::default()
            },
            10,
            0,
        )
        .map_err(text)?;
    Ok(json!({
        "scan": scan_json(&scan),
        "types": types.iter().map(|total| json!({
            "type": total.file_type,
            "files": total.files,
            "size": size(total.logical_bytes),
        })).collect::<Vec<_>>(),
        "top_level": root.entries.iter().take(15).map(|entry| json!({
            "path": scan.root.join(&entry.name),
            "folder": entry.is_folder,
            "files": entry.files,
            "size": size(entry.logical_bytes),
            "main_type": entry.main_type,
        })).collect::<Vec<_>>(),
        "largest_files": largest.iter().map(|file| file_json(file, None)).collect::<Vec<_>>(),
        "findings": findings_totals(store, &scan)?,
    }))
}

fn findings_totals(store: &ScanStore, scan: &SavedScan) -> Answer {
    let duplicates = store.duplicate_groups(scan.id, u32::MAX, 0).map_err(text)?;
    let reclaimable: u64 = duplicates
        .iter()
        .map(|group| group.logical_bytes - group.logical_bytes / group.file_count.max(1))
        .sum();
    let similar = store
        .similar_image_groups(scan.id, u32::MAX, 0)
        .map_err(text)?;
    let mut rules: HashMap<&'static str, (u64, u64)> = HashMap::new();
    store
        .visit_cleanup_candidates(scan.id, scanned_at(scan)?, "", |file, candidate| {
            let tally = rules.entry(candidate.kind.label()).or_default();
            tally.0 += 1;
            tally.1 += file.logical_bytes;
        })
        .map_err(text)?;
    let empty_folders = store
        .empty_directories(scan.id, u32::MAX, 0)
        .map_err(text)?
        .len();
    Ok(json!({
        "exact_duplicates": {
            "checked": scan.duplicates_analyzed,
            "groups": duplicates.len(),
            "reclaimable": size(reclaimable),
        },
        "similar_images": {
            "checked": scan.similar_images_analyzed,
            "groups": similar.len(),
        },
        "cleanup_candidates": CleanupKind::ALL.iter().filter_map(|kind| {
            rules.get(kind.label()).map(|(files, bytes)| json!({
                "rule": kind.label(),
                "files": files,
                "size": size(*bytes),
            }))
        }).collect::<Vec<_>>(),
        "empty_folders": empty_folders,
    }))
}

/// How files are filtered and ordered for `search`.
pub struct Search {
    pub query: String,
    pub file_type: Option<String>,
    pub older_than_days: Option<u64>,
    pub sort: Option<String>,
    pub folder: Option<PathBuf>,
    pub duplicates_only: bool,
    pub limit: u32,
    pub offset: u64,
}

pub fn search(store: &ScanStore, id: Option<i64>, search: Search) -> Answer {
    let scan = scan(store, id)?;
    let file_type = match &search.file_type {
        None => None,
        Some(wanted) => Some(
            FILE_TYPES
                .into_iter()
                .chain([scan_engine::OTHER_FILE_TYPE])
                .find(|known| known.eq_ignore_ascii_case(wanted.trim()))
                .ok_or_else(|| {
                    format!(
                        "Unknown file type {wanted}; use one of {}",
                        FILE_TYPES.join(", ")
                    )
                })?,
        ),
    };
    let sort = match search
        .sort
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("largest") => FileSort::Largest,
        Some("smallest") => FileSort::Smallest,
        Some("newest") => FileSort::Newest,
        Some("oldest") => FileSort::Oldest,
        Some("name") => FileSort::Name,
        Some(other) => {
            return Err(format!(
                "Unknown sort {other}; use largest, smallest, newest, oldest or name"
            ));
        }
    };
    let modified_before = search
        .older_than_days
        .map(|days| SystemTime::now() - Duration::from_secs(days.saturating_mul(86_400)));
    let filter = FileFilter {
        search: search.query.trim().to_string(),
        file_type,
        modified_before,
        sort,
        duplicates_only: search.duplicates_only,
        folder: search.folder,
    };
    let limit = search.limit.clamp(1, MAX_ROWS);
    let files = store
        .filtered_files(scan.id, &filter, limit + 1, search.offset)
        .map_err(text)?;
    let more = files.len() > limit as usize;
    let scanned_at = scanned_at(&scan)?;
    Ok(json!({
        "scan_id": scan.id,
        "offset": search.offset,
        "more": more,
        "files": files.iter().take(limit as usize).map(|file| file_json(file, Some(scanned_at))).collect::<Vec<_>>(),
    }))
}

/// The direct children of `folder` with their totals, largest first.
pub fn folder(store: &ScanStore, id: Option<i64>, folder: &Path) -> Answer {
    let scan = scan(store, id)?;
    if !folder.starts_with(&scan.root) {
        return Err(format!(
            "{} is outside scan {} of {}",
            folder.display(),
            scan.id,
            scan.root.display()
        ));
    }
    let summary = store.folder_summary(scan.id, folder).map_err(text)?;
    Ok(json!({
        "scan_id": scan.id,
        "folder": folder,
        "files": summary.files,
        "size": size(summary.logical_bytes),
        "entries": summary.entries.iter().take(MAX_ROWS as usize).map(|entry| json!({
            "path": folder.join(&entry.name),
            "folder": entry.is_folder,
            "files": entry.files,
            "size": size(entry.logical_bytes),
            "main_type": entry.main_type,
        })).collect::<Vec<_>>(),
    }))
}

/// One kind of finding, with the evidence and risk behind each item.
pub fn findings(store: &ScanStore, id: Option<i64>, kind: &str, limit: u32) -> Answer {
    let scan = scan(store, id)?;
    let limit = limit.clamp(1, MAX_ROWS);
    let members = 50;
    let items: Vec<Value> = match kind {
        "exact_duplicates" => store
            .duplicate_groups(scan.id, limit, 0)
            .map_err(text)?
            .into_iter()
            .map(|group| {
                let files = store.duplicate_group_files(scan.id, group.group_id, members)?;
                Ok(json!({
                    "group_id": group.group_id,
                    "copies": group.file_count,
                    "reclaimable": size(group.logical_bytes - group.logical_bytes / group.file_count.max(1)),
                    "files": files.iter().map(|file| file_json(file, None)).collect::<Vec<_>>(),
                }))
            })
            .collect::<rusqlite::Result<_>>()
            .map_err(text)?,
        "similar_images" => store
            .similar_image_groups(scan.id, limit, 0)
            .map_err(text)?
            .into_iter()
            .map(|group| {
                let files = store.similar_image_group_files(scan.id, group.group_id, members)?;
                Ok(json!({
                    "group_id": group.group_id,
                    "images": group.file_count,
                    "size": size(group.logical_bytes),
                    "files": files.iter().map(|(file, evidence)| {
                        let mut item = file_json(file, None);
                        item["bits_different"] = json!(evidence.distance);
                        item
                    }).collect::<Vec<_>>(),
                }))
            })
            .collect::<rusqlite::Result<_>>()
            .map_err(text)?,
        "cleanup_candidates" => {
            let mut found = Vec::new();
            store
                .visit_cleanup_candidates(scan.id, scanned_at(&scan)?, "", |file, candidate| {
                    if found.len() < limit as usize {
                        let mut item = file_json(&file, None);
                        item["rule"] = json!(candidate.kind.label());
                        item["evidence"] = json!(candidate.evidence);
                        found.push(item);
                    }
                })
                .map_err(text)?;
            found
        }
        "empty_folders" => store
            .empty_directories(scan.id, limit, 0)
            .map_err(text)?
            .into_iter()
            .map(|folder| {
                let risk = assess_risk(&folder.path, false);
                json!({ "path": folder.path, "risk": risk.tier.label(), "risk_reason": risk.reason })
            })
            .collect(),
        other => {
            return Err(format!(
                "Unknown finding {other}; use exact_duplicates, similar_images, cleanup_candidates or empty_folders"
            ));
        }
    };
    Ok(json!({ "scan_id": scan.id, "kind": kind, "items": items }))
}

/// How a scanned folder changed between two scans of it: totals, top-level folders, and
/// big files that are new.
pub fn compare(store: &ScanStore, older: Option<i64>, newer: Option<i64>) -> Answer {
    let newer = scan(store, newer)?;
    let older = match older {
        Some(id) => scan(store, Some(id))?,
        None => store
            .scans(SCAN_LOOKUP, 0)
            .map_err(text)?
            .into_iter()
            .find(|scan| {
                scan.root == newer.root
                    // Ids grow with each scan, even within one millisecond.
                    && scan.id < newer.id
                    && !scan.cancelled
            })
            .ok_or_else(|| {
                format!(
                    "{} has only been scanned once; scan it again later to compare",
                    newer.root.display()
                )
            })?,
    };
    let entries = |scan: &SavedScan| -> Result<HashMap<String, u64>, String> {
        Ok(store
            .folder_summary(scan.id, &newer.root)
            .map_err(text)?
            .entries
            .into_iter()
            .map(|entry| {
                (
                    entry.name.to_string_lossy().into_owned(),
                    entry.logical_bytes,
                )
            })
            .collect())
    };
    let (before, after) = (entries(&older)?, entries(&newer)?);
    let mut changes: Vec<(String, i128)> = before
        .keys()
        .chain(after.keys())
        .collect::<HashSet<_>>()
        .into_iter()
        .map(|name| {
            let change = i128::from(after.get(name).copied().unwrap_or(0))
                - i128::from(before.get(name).copied().unwrap_or(0));
            (name.clone(), change)
        })
        .filter(|(_, change)| *change != 0)
        .collect();
    changes.sort_by_key(|(_, change)| std::cmp::Reverse(change.abs()));
    let largest = |scan: &SavedScan, count: u32| {
        store.filtered_files(
            scan.id,
            &FileFilter {
                sort: FileSort::Largest,
                ..FileFilter::default()
            },
            count,
            0,
        )
    };
    // ponytail: "new" means absent from the older scan's 5,000 largest files, so a file
    // that was small before and grew counts as new; a per-path lookup would be exact.
    let known: HashSet<PathBuf> = largest(&older, 5000)
        .map_err(text)?
        .into_iter()
        .map(|file| file.path)
        .collect();
    let new_files: Vec<Value> = largest(&newer, 200)
        .map_err(text)?
        .iter()
        .filter(|file| !known.contains(&file.path))
        .take(20)
        .map(|file| file_json(file, None))
        .collect();
    let delta = i128::from(newer.progress.logical_bytes) - i128::from(older.progress.logical_bytes);
    Ok(json!({
        "folder": newer.root,
        "older": scan_json(&older),
        "newer": scan_json(&newer),
        "size_change": signed_size(delta),
        "file_count_change": i128::from(newer.progress.files) - i128::from(older.progress.files),
        "top_level_changes": changes.iter().take(15).map(|(name, change)| json!({
            "path": newer.root.join(name),
            "change": signed_size(*change),
        })).collect::<Vec<_>>(),
        "new_large_files": new_files,
    }))
}

fn scan_json(scan: &SavedScan) -> Value {
    json!({
        "id": scan.id,
        "folder": scan.root,
        "scanned": age(UNIX_EPOCH + Duration::from_millis(scan.started_unix_ms.max(0) as u64)),
        "started_unix_ms": scan.started_unix_ms,
        "complete": !scan.cancelled,
        "files": scan.progress.files,
        "size": size(scan.progress.logical_bytes),
        "unreadable_items": scan.progress.errors,
        "duplicates_checked": scan.duplicates_analyzed,
        "images_checked": scan.similar_images_analyzed,
    })
}

/// A file with its size, age, type, risk and, given the scan time, any cleanup rule it meets.
fn file_json(file: &FileRecord, scanned_at: Option<SystemTime>) -> Value {
    let risk = assess_risk(&file.path, file.read_only);
    let mut item = json!({
        "path": file.path,
        "size": size(file.logical_bytes),
        "type": file_type(&file.path),
        "modified": file.modified.map(age),
        "risk": risk.tier.label(),
        "risk_reason": risk.reason,
    });
    if let Some(candidate) = scanned_at.and_then(|at| cleanup_candidate(file, at)) {
        item["cleanup_rule"] = json!(candidate.kind.label());
        item["evidence"] = json!(candidate.evidence);
    }
    item
}

fn scanned_at(scan: &SavedScan) -> Result<SystemTime, String> {
    scan.started_at().map_err(text)
}

/// Bytes, both exact and readable.
fn size(bytes: u64) -> Value {
    json!({ "bytes": bytes, "text": human(bytes as f64) })
}

fn signed_size(bytes: i128) -> Value {
    let sign = if bytes < 0 { "-" } else { "+" };
    json!({ "bytes": bytes, "text": format!("{sign}{}", human(bytes.unsigned_abs() as f64)) })
}

fn human(bytes: f64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut value = bytes;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// "3 days ago", "2 years ago": enough for deciding what is old.
fn age(time: SystemTime) -> String {
    let Ok(elapsed) = SystemTime::now().duration_since(time) else {
        return "just now".into();
    };
    let days = elapsed.as_secs() / 86_400;
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=59 => format!("{days} days ago"),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use scan_engine::{ScanProgress, ScanSummary};

    fn file(path: &Path, bytes: u64) -> FileRecord {
        FileRecord {
            path: path.to_path_buf(),
            logical_bytes: bytes,
            created: None,
            modified: Some(UNIX_EPOCH + Duration::from_secs(1_600_000_000)),
            read_only: false,
        }
    }

    fn save(store: &mut ScanStore, root: &Path, files: &[FileRecord]) -> SavedScan {
        let mut writer = store.begin_scan(root, 1 << 20).expect("begin");
        for file in files {
            writer.insert_file(file).expect("insert");
        }
        let logical_bytes = files.iter().map(|file| file.logical_bytes).sum();
        writer
            .finish(
                &ScanSummary {
                    progress: ScanProgress {
                        files: files.len() as u64,
                        logical_bytes,
                        ..ScanProgress::default()
                    },
                    cancelled: false,
                    first_error: None,
                },
                0,
            )
            .expect("finish")
    }

    #[test]
    fn answers_cover_overview_search_findings_and_trends() -> Result<(), String> {
        let data = tempfile::tempdir().map_err(text)?;
        let root = data.path().join("home");
        let mut store = ScanStore::open(&data.path().join("scans.sqlite3")).map_err(text)?;
        let movie = root.join("Movies/trip.mov");
        let installer = root.join("Downloads/Tool.dmg");
        let first = save(
            &mut store,
            &root,
            &[file(&movie, 900), file(&installer, 300)],
        );
        let big = root.join("Movies/new.mov");
        let second = save(
            &mut store,
            &root,
            &[file(&movie, 900), file(&installer, 300), file(&big, 5000)],
        );

        let overview = overview(&store, None)?;
        assert_eq!(overview["scan"]["id"], second.id);
        assert_eq!(overview["largest_files"][0]["path"], json!(big));

        let found = search(
            &store,
            Some(first.id),
            Search {
                query: "tool".into(),
                file_type: None,
                older_than_days: Some(30),
                sort: None,
                folder: None,
                duplicates_only: false,
                limit: 10,
                offset: 0,
            },
        )?;
        assert_eq!(found["files"].as_array().map(Vec::len), Some(1));
        assert_eq!(found["files"][0]["path"], json!(installer));

        assert!(
            search(
                &store,
                None,
                Search {
                    query: String::new(),
                    file_type: Some("Spreadsheets".into()),
                    older_than_days: None,
                    sort: None,
                    folder: None,
                    duplicates_only: false,
                    limit: 10,
                    offset: 0,
                },
            )
            .is_err()
        );

        let trend = compare(&store, None, None)?;
        assert_eq!(trend["older"]["id"], first.id);
        assert_eq!(trend["size_change"]["bytes"], 5000);
        assert_eq!(trend["new_large_files"][0]["path"], json!(big));
        assert_eq!(
            trend["top_level_changes"][0]["path"],
            json!(root.join("Movies"))
        );

        let candidates = findings(&store, None, "cleanup_candidates", 10)?;
        assert!(candidates["items"].as_array().is_some());
        assert!(findings(&store, None, "everything", 10).is_err());
        Ok(())
    }

    #[test]
    fn sizes_read_both_ways() {
        assert_eq!(size(1536)["text"], "1.5 KiB");
        assert_eq!(signed_size(-2048)["text"], "-2.0 KiB");
    }
}
