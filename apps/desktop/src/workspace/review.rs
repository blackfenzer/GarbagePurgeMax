//! Findings for the scan open in Space: exact duplicates, similar images, cleanup
//! candidates by rule and empty folders. `findings` draws them on the Clean up tab.

use std::io;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::SystemTime;

use gpui_kit::{AppContext as _, Context, Image, ImageFormat, Task};
use scan_engine::{
    CleanupCandidate, CleanupKind, DirectoryRecord, FileRecord, image_preview, is_hashable_image,
};
use scan_store::{DuplicateEvidence, ReviewGroup, SavedScan, SimilarImageEvidence};

use super::{Workspace, storage};

mod findings;
mod status;

const PAGE_SIZE: u32 = 30;
/// Cards shown for one group. Candidate groups can hold thousands of files.
const MAX_CARDS: usize = 200;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ReviewKind {
    #[default]
    ExactDuplicates,
    SimilarImages,
    CleanupCandidates,
    EmptyFolders,
}

type GroupsAndCandidates = (Vec<ReviewGroup>, Vec<Vec<Member>>, Vec<DirectoryRecord>);

/// A group member and the saved evidence for its match.
struct Member {
    file: FileRecord,
    evidence: Option<Evidence>,
    preview: Option<Arc<Image>>,
    preview_error: Option<String>,
}

impl Member {
    fn new(file: FileRecord, evidence: Option<Evidence>) -> Self {
        Self {
            file,
            evidence,
            preview: None,
            preview_error: None,
        }
    }
}

struct PreviewRequest(Arc<AtomicBool>);
impl Drop for PreviewRequest {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

enum Evidence {
    Exact(DuplicateEvidence),
    Similar(SimilarImageEvidence),
    Cleanup(CleanupCandidate),
}

/// Groups for the scan open in Scan Results. Exact, similar, and cleanup groups stay in separate tabs.
#[derive(Default)]
pub(super) struct Review {
    scan: Option<SavedScan>,
    kind: ReviewKind,
    groups: Vec<ReviewGroup>,
    offset: u64,
    has_next: bool,
    selected_group: Option<u64>,
    members: Vec<Member>,
    /// Cleanup candidates by `CleanupKind::ALL` position. Group ids are positions plus one.
    candidate_groups: Vec<Vec<Member>>,
    empty_folders: Vec<DirectoryRecord>,
    loading: bool,
    error: Option<String>,
    request: Option<Task<()>>,
    preview_request: Option<PreviewRequest>,
    keeper: Option<PathBuf>,
    /// An exact-duplicate group whose other copies to queue once its files have loaded:
    /// its checkbox was ticked before the group was open.
    queue_when_loaded: Option<u64>,
    /// The Clean up tab's own search: only items whose path contains it are listed.
    search: String,
    /// The candidate rule to select once its kind has loaded, by `CleanupKind::ALL` position
    /// plus one.
    wanted_group: Option<u64>,
    /// Totals for every kind, for the findings nav and the "Can go" figure.
    findings: Option<Findings>,
    findings_request: Option<Task<()>>,
}

/// How many items a finding holds and the bytes they use.
#[derive(Clone, Copy, Default)]
struct Tally {
    items: u64,
    bytes: u64,
}

/// Per-scan totals. Exact duplicates count groups and the bytes freed by keeping one copy
/// of each; similar images count groups and their bytes, which are never added to "Can go"
/// because they are a heuristic match.
struct Findings {
    scan_id: i64,
    exact: Tally,
    similar: Tally,
    rules: [Tally; CleanupKind::ALL.len()],
    empty_folders: u64,
}

impl Review {
    pub(super) fn open(&mut self, scan: Option<SavedScan>, cx: &mut Context<Workspace>) {
        let same_scan = self.scan.as_ref().map(|scan| scan.id) == scan.as_ref().map(|scan| scan.id);
        self.scan = scan;
        if !same_scan || self.groups.is_empty() {
            self.load_groups(0, cx);
        }
        if !same_scan || self.findings.is_none() {
            self.load_findings(cx);
        }
    }

    /// Lists only items whose path contains `query`, keeping the selected rule.
    pub(super) fn set_search(&mut self, query: &str, cx: &mut Context<Workspace>) {
        let query = query.trim();
        if self.search == query {
            return;
        }
        self.search = query.to_string();
        if self.kind == ReviewKind::CleanupCandidates {
            self.wanted_group = self.selected_group;
        }
        self.load_groups(0, cx);
    }

    /// Whether a search narrows the list, for the empty-list message.
    pub(super) fn searching(&self) -> bool {
        !self.search.is_empty()
    }

    /// Reloads the current finding and the totals, keeping the selected rule.
    pub(super) fn refresh(&mut self, cx: &mut Context<Workspace>) {
        if self.scan.is_none() {
            return;
        }
        if self.kind == ReviewKind::CleanupCandidates {
            self.wanted_group = self.selected_group;
        }
        self.load_groups(self.offset, cx);
        self.load_findings(cx);
    }

    fn load_findings(&mut self, cx: &mut Context<Workspace>) {
        self.findings = None;
        let Some(scan) = &self.scan else {
            self.findings_request = None;
            return;
        };
        let scan_id = scan.id;
        let scanned_at = scan.started_at();
        self.findings_request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    load_findings(scan_id, scanned_at?).map_err(io::Error::other)
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let review = &mut workspace.review;
                if review.scan.as_ref().map(|scan| scan.id) != Some(scan_id) {
                    return;
                }
                match result {
                    Ok(findings) => review.findings = Some(findings),
                    Err(error) => review.error = Some(format!("Could not count findings: {error}")),
                }
                cx.notify();
            });
        }));
    }

    /// Shows one cleanup-candidate rule, by `CleanupKind::ALL` position.
    fn show_rule(&mut self, rule: usize, cx: &mut Context<Workspace>) {
        let group_id = rule as u64 + 1;
        if self.kind == ReviewKind::CleanupCandidates && !self.loading {
            self.select_group(group_id, cx);
            return;
        }
        self.kind = ReviewKind::CleanupCandidates;
        self.wanted_group = Some(group_id);
        self.load_groups(0, cx);
    }

    /// The first listed empty folder, for the smoke run.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn first_empty_folder(&self) -> Option<PathBuf> {
        self.empty_folders.first().map(|folder| folder.path.clone())
    }

    /// How many groups are listed, for the smoke run.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn group_count(&self) -> usize {
        self.groups.len()
    }

    /// The first listed group's id, for the smoke run.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn first_group_id(&self) -> Option<u64> {
        self.groups.first().map(|group| group.group_id)
    }

    /// Closes the open duplicate or similar-image group.
    fn collapse(&mut self, cx: &mut Context<Workspace>) {
        self.request.take();
        self.preview_request.take();
        self.selected_group = None;
        self.members.clear();
        self.keeper = None;
        self.queue_when_loaded = None;
        self.loading = false;
        cx.notify();
    }

    pub(super) fn show(&mut self, kind: ReviewKind, cx: &mut Context<Workspace>) {
        if self.kind != kind {
            self.kind = kind;
            self.load_groups(0, cx);
        }
    }

    fn load_groups(&mut self, offset: u64, cx: &mut Context<Workspace>) {
        self.request.take();
        self.preview_request.take();
        self.groups.clear();
        self.members.clear();
        self.candidate_groups.clear();
        self.empty_folders.clear();
        self.offset = offset;
        self.has_next = false;
        self.selected_group = None;
        self.keeper = None;
        self.queue_when_loaded = None;
        self.error = None;
        let Some(scan) = &self.scan else {
            self.loading = false;
            cx.notify();
            return;
        };
        let scan_id = scan.id;
        let scanned_at = scan.started_at();
        self.loading = true;
        let kind = self.kind;
        let search = self.search.clone();
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    load_groups(kind, scan_id, &search, offset, scanned_at?)
                        .map_err(io::Error::other)
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let review = &mut workspace.review;
                review.loading = false;
                match result {
                    Ok((mut groups, candidate_groups, mut folders)) => {
                        review.candidate_groups = candidate_groups;
                        review.has_next =
                            groups.len() > PAGE_SIZE as usize || folders.len() > PAGE_SIZE as usize;
                        folders.truncate(PAGE_SIZE as usize);
                        review.empty_folders = folders;
                        groups.truncate(PAGE_SIZE as usize);
                        review.offset = offset;
                        let wanted = review.wanted_group.take();
                        let first = wanted
                            .filter(|wanted| groups.iter().any(|group| group.group_id == *wanted))
                            .or_else(|| groups.first().map(|group| group.group_id));
                        review.groups = groups;
                        if let Some(group_id) = first {
                            review.select_group(group_id, cx);
                        }
                    }
                    Err(error) => review.error = Some(format!("Could not load groups: {error}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn select_group(&mut self, group_id: u64, cx: &mut Context<Workspace>) {
        self.keeper = None;
        let Some(scan_id) = self.scan.as_ref().map(|scan| scan.id) else {
            return;
        };
        self.error = None;
        if matches!(
            self.kind,
            ReviewKind::CleanupCandidates | ReviewKind::EmptyFolders
        ) {
            // Candidates arrive with their groups, so selection needs no query.
            self.selected_group = Some(group_id);
            cx.notify();
            return;
        }
        self.request.take();
        self.preview_request.take();
        self.selected_group = Some(group_id);
        self.members.clear();
        self.loading = true;
        let kind = self.kind;
        let cancel = Arc::new(AtomicBool::new(false));
        self.preview_request = Some(PreviewRequest(Arc::clone(&cancel)));
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    load_members(kind, scan_id, group_id, &cancel).map_err(io::Error::other)
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let review = &mut workspace.review;
                if review.selected_group != Some(group_id)
                    || review.kind != kind
                    || review.scan.as_ref().map(|scan| scan.id) != Some(scan_id)
                {
                    return;
                }
                review.loading = false;
                match result {
                    Ok(members) => {
                        review.members = members;
                        // Keep a sensible copy unless the user picks another.
                        if review.keeper.is_none() {
                            review.keeper = default_keeper(kind, &review.members);
                        }
                    }
                    Err(error) => review.error = Some(format!("Could not load group: {error}")),
                }
                if review.queue_when_loaded.take() == Some(group_id) {
                    workspace.queue_open_group(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

fn load_findings(
    scan_id: i64,
    scanned_at: SystemTime,
) -> Result<Findings, Box<dyn std::error::Error + Send + Sync>> {
    let store = storage::open()?;
    let mut findings = Findings {
        scan_id,
        exact: Tally::default(),
        similar: Tally::default(),
        rules: [Tally::default(); CleanupKind::ALL.len()],
        empty_folders: 0,
    };
    for group in store.duplicate_groups(scan_id, u32::MAX, 0)? {
        let each = group.logical_bytes / group.file_count.max(1);
        findings.exact.items += 1;
        findings.exact.bytes += group.logical_bytes.saturating_sub(each);
    }
    for group in store.similar_image_groups(scan_id, u32::MAX, 0)? {
        findings.similar.items += 1;
        findings.similar.bytes += group.logical_bytes;
    }
    findings.empty_folders = store.empty_directories(scan_id, u32::MAX, 0)?.len() as u64;
    // ponytail: walks every indexed file again when the candidates list loads; share the
    // pass with `load_groups` if large scans make the tab slow to fill.
    store.visit_cleanup_candidates(scan_id, scanned_at, "", |file, candidate| {
        if let Some(rule) = CleanupKind::ALL
            .iter()
            .position(|kind| *kind == candidate.kind)
        {
            findings.rules[rule].items += 1;
            findings.rules[rule].bytes += file.logical_bytes;
        }
    })?;
    Ok(findings)
}

pub(super) fn date(time: Option<SystemTime>) -> String {
    time.and_then(|time| jiff::Timestamp::try_from(time).ok())
        .map(|time| time.strftime("%F").to_string())
        .unwrap_or_else(|| "—".into())
}

fn load_groups(
    kind: ReviewKind,
    scan_id: i64,
    search: &str,
    offset: u64,
    scanned_at: SystemTime,
) -> Result<GroupsAndCandidates, Box<dyn std::error::Error + Send + Sync>> {
    let store = storage::open()?;
    Ok(match kind {
        ReviewKind::ExactDuplicates => (
            store.duplicate_groups_matching(scan_id, search, PAGE_SIZE + 1, offset)?,
            Vec::new(),
            Vec::new(),
        ),
        ReviewKind::SimilarImages => (
            store.similar_image_groups_matching(scan_id, search, PAGE_SIZE + 1, offset)?,
            Vec::new(),
            Vec::new(),
        ),
        ReviewKind::EmptyFolders => {
            let folders =
                store.empty_directories_matching(scan_id, search, PAGE_SIZE + 1, offset)?;
            let groups = if folders.is_empty() {
                Vec::new()
            } else {
                vec![ReviewGroup {
                    group_id: 1,
                    file_count: folders.len().min(PAGE_SIZE as usize) as u64,
                    logical_bytes: 0,
                }]
            };
            (groups, Vec::new(), folders)
        }
        ReviewKind::CleanupCandidates => {
            let mut by_kind: Vec<Vec<Member>> =
                CleanupKind::ALL.iter().map(|_| Vec::new()).collect();
            let mut totals: Vec<ReviewGroup> = CleanupKind::ALL
                .iter()
                .enumerate()
                .map(|(index, _)| ReviewGroup {
                    group_id: index as u64 + 1,
                    file_count: 0,
                    logical_bytes: 0,
                })
                .collect();
            store.visit_cleanup_candidates(scan_id, scanned_at, search, |file, candidate| {
                let index = CleanupKind::ALL
                    .iter()
                    .position(|kind| *kind == candidate.kind)
                    .expect("every kind is listed");
                totals[index].file_count += 1;
                totals[index].logical_bytes = totals[index]
                    .logical_bytes
                    .saturating_add(file.logical_bytes);
                if by_kind[index].len() < MAX_CARDS {
                    by_kind[index].push(Member::new(file, Some(Evidence::Cleanup(candidate))));
                }
            })?;
            let groups = totals
                .into_iter()
                .filter(|group| group.file_count > 0)
                .collect();
            (groups, by_kind, Vec::new())
        }
    })
}

fn load_members(
    kind: ReviewKind,
    scan_id: i64,
    group_id: u64,
    cancelled: &AtomicBool,
) -> Result<Vec<Member>, Box<dyn std::error::Error + Send + Sync>> {
    let store = storage::open()?;
    let mut members: Vec<Member> = match kind {
        ReviewKind::ExactDuplicates => {
            let files = store.duplicate_group_files(scan_id, group_id, MAX_CARDS as u32)?;
            let mut evidence = store.duplicate_evidence(scan_id, &files)?;
            files
                .into_iter()
                .map(|file| {
                    let found = evidence.remove(&file.path).map(Evidence::Exact);
                    Member::new(file, found)
                })
                .collect()
        }
        ReviewKind::SimilarImages => store
            .similar_image_group_files(scan_id, group_id, MAX_CARDS as u32)?
            .into_iter()
            .map(|(file, evidence)| Member::new(file, Some(Evidence::Similar(evidence))))
            .collect(),
        ReviewKind::CleanupCandidates | ReviewKind::EmptyFolders => Vec::new(),
    };
    for member in &mut members {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        if is_hashable_image(&member.file.path) {
            match image_preview(&member.file, cancelled) {
                Ok(png) => {
                    member.preview = Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
                }
                Err(error) => member.preview_error = Some(format!("Preview unavailable: {error}")),
            }
        }
    }
    Ok(members)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The copy kept by default. Exact copies keep the oldest (by creation, then modification,
/// then path), as the original is usually made first; similar images keep the largest,
/// which is usually the best quality.
fn default_keeper(kind: ReviewKind, members: &[Member]) -> Option<PathBuf> {
    let member = match kind {
        ReviewKind::SimilarImages => members.iter().max_by_key(|member| {
            (
                member.file.logical_bytes,
                std::cmp::Reverse(member.file.path.clone()),
            )
        }),
        _ => members.iter().min_by_key(|member| {
            (
                member.file.created.or(member.file.modified),
                member.file.path.clone(),
            )
        }),
    };
    member.map(|member| member.file.path.clone())
}
