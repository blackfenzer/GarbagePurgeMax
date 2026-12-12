//! Answers the local remote that `clinical-mcp` uses, so an AI can read the app's state,
//! show files and findings, start scans and checks, and queue or move items. Every command
//! goes through the same checks as the buttons, and moving needs the user's own approval.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use clinical_remote::{Command, Finding, Reply, Tab as RemoteTab};
use gpui_kit::{Context, Task, Window};
use serde_json::json;

use super::clinical::Tab;
use super::review::ReviewKind;
use super::{Page, Workspace};

/// How often the app picks up remote commands.
const POLL: Duration = Duration::from_millis(80);

/// Starts the remote. The returned task owns it and answers commands on the main thread;
/// dropping the task stops listening and removes the ticket.
pub(super) fn start(window: &mut Window, cx: &mut Context<Workspace>) -> std::io::Result<Task<()>> {
    let remote = clinical_remote::data_dir().and_then(|data| clinical_remote::serve(&data))?;
    Ok(cx.spawn_in(window, async move |workspace, cx| {
        loop {
            loop {
                match remote.incoming.try_recv() {
                    Ok(request) => {
                        let reply = workspace
                            .update_in(cx, |workspace, window, cx| {
                                workspace.handle_remote(request.command, window, cx)
                            })
                            .unwrap_or_else(|_| Reply::refused("The window closed"));
                        let _ = request.reply.send(reply);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            cx.background_executor().timer(POLL).await;
        }
    }))
}

impl Workspace {
    /// Starts or stops the remote to match the Settings switch.
    pub(super) fn sync_claude_remote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.preferences.claude_remote && !cfg!(feature = "ui-smoke");
        if !wanted {
            self.claude_remote = None;
            self.claude_remote_error = None;
        } else if self.claude_remote.is_none() {
            match start(window, cx) {
                Ok(task) => {
                    self.claude_remote = Some(task);
                    self.claude_remote_error = None;
                }
                Err(error) => {
                    log::warn!("Could not open the Claude connection: {error}");
                    self.claude_remote_error = Some(error.to_string());
                }
            }
        }
        cx.notify();
    }

    /// Carries out one remote command, as the matching button would.
    pub(super) fn handle_remote(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Reply {
        let reply = match command {
            Command::Status => Reply::ok("Clinical is running").with_data(self.remote_status()),
            Command::ShowTab { tab } => {
                self.open_tab(tab_of(tab), cx);
                Reply::ok(format!("Showing {tab:?}"))
            }
            Command::ShowPath { path, note } => self.remote_show_path(path, note, cx),
            Command::ShowFinding { finding } => {
                self.open_tab(Tab::CleanUp, cx);
                self.review.show(kind_of(finding), cx);
                Reply::ok(format!("Showing {finding:?} in Clean up"))
            }
            Command::Search { tab, query } => {
                self.open_tab(tab_of(tab), cx);
                let input = self.search_input().clone();
                input.update(cx, |input, cx| input.set_value(query.clone(), window, cx));
                // Setting the text does not raise the input's change event, so apply it.
                match tab {
                    RemoteTab::Space => {
                        self.space_map.search_for(query.trim());
                        self.results.search_changed(cx);
                    }
                    RemoteTab::CleanUp => self.review.set_search(&query, cx),
                    RemoteTab::History => {}
                }
                Reply::ok(format!("Searching {tab:?} for “{query}”"))
            }
            Command::StartScan { path } => {
                if !path.is_dir() {
                    Reply::refused(format!("{} is not a folder", path.display()))
                } else if !self.can_start_scan() {
                    Reply::refused("A scan, check or cleanup is already running")
                } else {
                    self.scan_again(path.clone(), cx);
                    Reply::ok(format!(
                        "Scanning {}. Ask for status until scanning is false.",
                        path.display()
                    ))
                }
            }
            Command::RunImageCheck => match self.results.saved_scan().cloned().or_else(|| {
                // With nothing open, the check runs on the newest saved scan.
                let newest = super::storage::open()
                    .ok()?
                    .scans(1, 0)
                    .ok()?
                    .into_iter()
                    .next()?;
                self.results.open_saved(newest.clone(), cx);
                Some(newest)
            }) {
                None => Reply::refused("No scan is open"),
                Some(_) if !self.can_start_scan() => {
                    Reply::refused("A scan, check or cleanup is already running")
                }
                Some(scan) => {
                    self.start_analysis(scan, cx);
                    Reply::ok(
                        "Checking for duplicates and look-alike photos. Ask for status until analysing is false.",
                    )
                }
            },
            Command::QueueItems { items, reason } => self.remote_queue(items, reason, cx),
            Command::MoveQueuedToTrash { approval } => self.remote_move(approval, cx),
        };
        cx.notify();
        reply
    }

    fn remote_status(&self) -> serde_json::Value {
        let scan = self.results.saved_scan().map(|scan| {
            json!({
                "id": scan.id,
                "root": scan.root,
                "files": scan.progress.files,
                "logical_bytes": scan.progress.logical_bytes,
                "cancelled": scan.cancelled,
                "duplicates_checked": scan.duplicates_analyzed,
                "images_checked": scan.similar_images_analyzed,
            })
        });
        let queue: Vec<_> = self
            .cleanup
            .queued()
            .iter()
            .map(|item| {
                json!({
                    "id": item.id,
                    "path": item.entry.source,
                    "logical_bytes": item.entry.proof.logical_bytes,
                    "reason": item.entry.reason,
                    "claude_note": self.cleanup.notes.get(&item.entry.source),
                })
            })
            .collect();
        json!({
            "tab": match self.tab {
                Tab::Space => "space",
                Tab::CleanUp => "clean_up",
                Tab::History => "history",
            },
            "open_scan": scan,
            "scanning": self.scan.active.is_some(),
            "analysing": self.scan.analysis.is_some(),
            "cleanup_busy": self.cleanup.busy,
            "cleanup_status": self.cleanup.status_message(),
            "queue": queue,
        })
    }

    fn remote_show_path(
        &mut self,
        path: PathBuf,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) -> Reply {
        if let Err(refusal) = self.open_scan_with(&path, cx) {
            return refusal;
        }
        self.open_tab(Tab::Space, cx);
        self.results.clear_selection();
        if !self.space_map.reveal(&path, cx) {
            return Reply::refused(format!(
                "{} is not inside the open scan. Start a scan of its folder first.",
                path.display()
            ));
        }
        self.ai_tour = note.map(|note| (path.clone(), note));
        Reply::ok(format!("Showing {}", path.display()))
    }

    /// Opens the newest saved scan that holds `path`, unless the open scan already does, as
    /// History's Open button would.
    fn open_scan_with(
        &mut self,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) -> Result<(), Reply> {
        if self
            .results
            .saved_scan()
            .is_some_and(|scan| path.starts_with(&scan.root))
        {
            return Ok(());
        }
        let scans = super::storage::open()
            .and_then(|store| store.scans(500, 0).map_err(std::io::Error::other))
            .map_err(|error| Reply::refused(format!("Could not read the saved scans: {error}")))?;
        let scan = scans
            .into_iter()
            .find(|scan| path.starts_with(&scan.root))
            .ok_or_else(|| {
                Reply::refused(format!(
                    "No saved scan holds {}. Start a scan of its folder first.",
                    path.display()
                ))
            })?;
        self.results.open_saved(scan, cx);
        Ok(())
    }

    fn remote_queue(
        &mut self,
        items: Vec<clinical_remote::QueueItem>,
        reason: String,
        cx: &mut Context<Self>,
    ) -> Reply {
        let Some(first) = items.first() else {
            return Reply::refused("Nothing to queue");
        };
        if let Err(refusal) = self.open_scan_with(&first.path.clone(), cx) {
            return refusal;
        }
        let Some(scan) = self.results.saved_scan().cloned() else {
            return Reply::refused("No scan is open");
        };
        if self.cleanup.busy || !self.can_start_scan() {
            return Reply::refused("A scan, check or cleanup is running; try again when it ends");
        }
        let count = items.len();
        for item in &items {
            self.cleanup.notes.insert(item.path.clone(), reason.clone());
        }
        self.queue_suggested(
            scan,
            items
                .into_iter()
                .map(|item| (item.path, item.keeper))
                .collect(),
            cx,
        );
        // Opening the tab would reload the queue mid-check, so only its findings load;
        // the queue reloads itself when the check ends.
        self.tab = Tab::CleanUp;
        self.load_page(Page::Review, cx);
        Reply::ok(format!(
            "Checking {count} items before queueing. Nothing has moved. Ask for status to see the queue and any refusals."
        ))
    }

    fn remote_move(&mut self, approval: String, cx: &mut Context<Self>) -> Reply {
        let approval = approval.trim().to_string();
        if approval.chars().count() < 2 {
            return Reply::refused("Pass the user's own words approving the move; ask them first");
        }
        let queued: Vec<PathBuf> = self
            .cleanup
            .queued()
            .iter()
            .map(|item| item.entry.source.clone())
            .collect();
        if queued.is_empty() {
            return Reply::refused("The queue is empty");
        }
        if self.cleanup.busy || !self.can_start_scan() {
            return Reply::refused("A scan, check or cleanup is running; try again when it ends");
        }
        record_approval(&approval, &queued);
        self.cleanup.confirm_queue();
        self.execute_cleanup(cx);
        self.show_toast(
            format!(
                "Claude moved {} to the Trash after you said “{approval}”. Restore from History.",
                super::scan::count(queued.len() as u64, "item")
            ),
            Some(("Open History", Page::History)),
            cx,
        );
        Reply::ok(format!(
            "Moving {} to the Trash. Each is checked again first; ask for status for the result.",
            queued.len()
        ))
    }
}

/// Appends the user's approval and the items it covered to `ai-actions.log` in the app's
/// data folder, so a move made through the remote can be traced to the words that allowed it.
fn record_approval(approval: &str, items: &[PathBuf]) {
    let Ok(data) = clinical_remote::data_dir() else {
        return;
    };
    let when = jiff::Timestamp::now();
    let mut line = format!("{when} move-to-trash approved: {approval:?}\n");
    for item in items {
        line.push_str(&format!("  {}\n", item.display()));
    }
    let written = OpenOptions::new()
        .create(true)
        .append(true)
        .open(data.join("ai-actions.log"))
        .and_then(|mut log| log.write_all(line.as_bytes()));
    if let Err(error) = written {
        log::warn!("Could not record the approval: {error}");
    }
}

fn tab_of(tab: RemoteTab) -> Tab {
    match tab {
        RemoteTab::Space => Tab::Space,
        RemoteTab::CleanUp => Tab::CleanUp,
        RemoteTab::History => Tab::History,
    }
}

fn kind_of(finding: Finding) -> ReviewKind {
    match finding {
        Finding::ExactDuplicates => ReviewKind::ExactDuplicates,
        Finding::SimilarImages => ReviewKind::SimilarImages,
        Finding::CleanupCandidates => ReviewKind::CleanupCandidates,
        Finding::EmptyFolders => ReviewKind::EmptyFolders,
    }
}
