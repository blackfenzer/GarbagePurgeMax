//! The cleanup queue and recovery journal. The Clean up tab's tray shows the queue; History
//! lists moved and restored items with their Restore actions.

use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use cleanup_engine::NativeTrash;
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    AppContext as _, Context, Div, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Task, div, px,
};
use scan_store::{CleanupItem, CleanupState, SavedScan};

use super::ui::{self, Tone, Variant, color};
use super::{Page, Workspace, scan::format_bytes, storage};

pub(super) mod job;
#[cfg(test)]
mod tests;

const HISTORY_PAGE: u32 = 30;

#[derive(Default)]
pub(super) struct Cleanup {
    queue: Vec<CleanupItem>,
    history: Vec<CleanupItem>,
    has_next: bool,
    pub(super) busy: bool,
    confirm: bool,
    restore_confirm: Option<i64>,
    status: Option<String>,
    cancel: Option<Arc<AtomicBool>>,
    request: Option<Task<()>>,
    /// Claude's reason for each item it suggested, shown on the item until the app closes.
    pub(super) notes: std::collections::HashMap<PathBuf, String>,
}

/// Which checks a queued item must pass.
#[derive(Clone, Copy)]
enum QueueMode {
    /// A reviewed finding: a metadata candidate, empty folder or verified copy.
    Findings,
    /// Any indexed item you picked yourself.
    Picked,
    /// Claude's suggestion: a finding when it is one, otherwise as if picked.
    Suggested,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Cleanup {
    /// The queue entry for `path`, if it is queued.
    /// The queued items, oldest first.
    pub(super) fn queued(&self) -> &[CleanupItem] {
        &self.queue
    }

    /// The tray's last status line.
    pub(super) fn status_message(&self) -> Option<&str> {
        self.status.as_deref()
    }

    /// Marks the queue confirmed, as the tray's confirm step does.
    pub(super) fn confirm_queue(&mut self) {
        self.confirm = true;
    }

    /// How many items wait in the queue, for the smoke run.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn queued_count(&self) -> usize {
        self.queue.len()
    }

    /// The tray's status line, for the smoke run.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn status_text(&self) -> Option<String> {
        self.status.clone()
    }

    pub(super) fn queued_id(&self, path: &Path) -> Option<i64> {
        self.queue
            .iter()
            .find(|item| item.entry.source == path)
            .map(|item| item.id)
    }

    /// Moved, restored and refused items loaded so far, newest first.
    pub(super) fn recovery(&self) -> &[CleanupItem] {
        &self.history
    }

    pub(super) fn has_more_recovery(&self) -> bool {
        self.has_next
    }

    /// Loads the queue and recovery history. An `offset` above zero appends the next page
    /// of history instead of starting over.
    pub(super) fn load(&mut self, offset: u64, cx: &mut Context<Workspace>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.confirm = false;
        self.restore_confirm = None;
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut store = storage::open()?;
                    // An active process owns the lock; only abandoned intents are reconciled.
                    match store.cleanup_session() {
                        Ok(session) => drop(session),
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                        Err(error) => return Err(error),
                    }
                    Ok::<_, std::io::Error>((
                        store.cleanup_items(true, 200, 0)?,
                        store.cleanup_items(false, HISTORY_PAGE + 1, offset)?,
                    ))
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let cleanup = &mut workspace.cleanup;
                cleanup.busy = false;
                match result {
                    Ok((queue, mut history)) => {
                        cleanup.queue = queue;
                        cleanup.has_next = history.len() > HISTORY_PAGE as usize;
                        history.truncate(HISTORY_PAGE as usize);
                        if offset == 0 {
                            cleanup.history = history;
                        } else {
                            cleanup.history.extend(history);
                        }
                    }
                    Err(error) => {
                        cleanup.status = Some(format!("Could not load cleanup history: {error}"))
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The Clean up tab's right column: queued items, what they free, and Move to Trash.
    /// `locked` is true while a scan, analysis or settings change must finish first.
    pub(super) fn render_tray(&self, locked: bool, cx: &Context<Workspace>) -> Div {
        let bytes = self.queue.iter().fold(0_u64, |sum, item| {
            sum.saturating_add(item.entry.proof.logical_bytes)
        });
        let count = self.queue.len();
        // Empties the whole queue at once; like each row's ×, nothing moves.
        let clear =
            (count > 1).then(|| {
                let ids: Vec<i64> = self.queue.iter().map(|item| item.id).collect();
                let button = ui::with_tooltip(
                    ui::button("clear-queue", "Clear all", Variant::Quiet, !self.busy, true)
                        .rounded(px(ui::PILL))
                        .text_color(color(ui::ON_DARK_MUTED)),
                    "Remove every item from the queue. Nothing is moved.",
                );
                if self.busy {
                    button
                } else {
                    button.on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.remove_cleanup(ids.clone(), cx)
                    }))
                }
            });
        // The queue is the one dark card: it is where files actually move.
        let caption = |text: String| ui::caption(text).text_color(color(ui::ON_DARK_MUTED));
        let mut tray = ui::soft_card()
            .bg(color(ui::WARM_INK))
            .text_color(color(ui::WHITE))
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .gap(px(14.))
            .p(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Queue"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .children(clear)
                            .child(caption(count.to_string())),
                    ),
            );
        if self.queue.is_empty() {
            tray = tray.child(
                div()
                    .px(px(8.))
                    .py(px(28.))
                    .rounded(px(16.))
                    .bg(color(ui::DARK_SUBTLE))
                    .text_size(px(13.))
                    .text_color(color(ui::ON_DARK_MUTED))
                    .text_center()
                    .child("Tick items to queue them"),
            );
        } else {
            tray = tray.child(
                div()
                    .id("queue-items")
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .children(self.queue.iter().map(|item| {
                        let id = item.id;
                        let source = &item.entry.source;
                        let name = source
                            .file_name()
                            .unwrap_or(source.as_os_str())
                            .to_string_lossy()
                            .into_owned();
                        let remove = ui::with_tooltip(
                            ui::row_icon_button(("remove-queued", id as u64), IconName::Close)
                                .size(px(24.))
                                .text_color(color(ui::ON_DARK_MUTED)),
                            "Remove from queue",
                        );
                        let remove = if self.busy {
                            remove.opacity(0.45)
                        } else {
                            remove.on_click(cx.listener(move |workspace, _, _, cx| {
                                workspace.remove_cleanup(vec![id], cx)
                            }))
                        };
                        // A newly queued item eases in.
                        ui::enter(
                            ("queued-row", id as usize),
                            6.,
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(13.))
                                .child(ui::with_tooltip(
                                    div()
                                        .id(("queued-name", id as u64))
                                        .flex_1()
                                        .min_w(px(0.))
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .child(name),
                                    source.display().to_string(),
                                ))
                                .children(self.notes.get(source).map(|reason| {
                                    ui::claude_chip(("queued-claude", id as u64), reason)
                                }))
                                .child(
                                    div()
                                        .flex_none()
                                        .text_color(color(ui::ON_DARK_MUTED))
                                        .child(format_bytes(item.entry.proof.logical_bytes)),
                                )
                                .child(remove),
                        )
                    })),
            );
        }
        tray = tray.child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .pt(px(14.))
                .border_t_1()
                .border_color(color(ui::DARK_LINE))
                .child(caption("Frees".into()).pb(px(4.)))
                .child(
                    div()
                        .font_family(ui::HEADING_FONT)
                        .text_size(px(26.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(ui::WHITE))
                        .child(format_bytes(bytes)),
                ),
        );
        let can_move = !self.busy && !locked && !self.queue.is_empty() && NativeTrash::supported();
        if self.confirm {
            tray = tray.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .p(px(14.))
                    .rounded(px(18.))
                    .bg(color(ui::DARK_SUBTLE))
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(format!(
                                "Move {} to Trash?",
                                super::scan::count(count as u64, "item")
                            ))
                            .child(ui::info_hint(
                                "move-why",
                                "Each item is checked again first; anything that changed since the scan stays put. Kept copies stay in place. Close apps using these files.",
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child({
                                let button = ui::button("confirm-cleanup", "Move", Variant::Danger, can_move, true)
                                    .flex_1()
                                    .rounded(px(ui::PILL));
                                if can_move {
                                    button.on_click(cx.listener(|workspace, _, _, cx| workspace.execute_cleanup(cx)))
                                } else {
                                    button
                                }
                            })
                            .child(
                                ui::button("cancel-confirm-cleanup", "Cancel", Variant::Ghost, true, true)
                                    .flex_1()
                                    .rounded(px(ui::PILL))
                                    .on_click(cx.listener(|workspace, _, _, cx| {
                                        workspace.cleanup.confirm = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        } else {
            // Moving files is the one destructive step: a plain warm red, not the rainbow.
            let button = ui::button(
                "review-cleanup-confirmation",
                "",
                Variant::Danger,
                can_move,
                false,
            )
            .w_full()
            .py(px(10.))
            .rounded(px(ui::PILL))
            .child(Icon::new(IconName::Trash).small())
            .child("Move to Trash…");
            let button = if can_move {
                button.on_click(cx.listener(|workspace, _, _, cx| {
                    workspace.cleanup.confirm = true;
                    cx.notify();
                }))
            } else if locked {
                ui::with_tooltip(button, "Wait for the scan or analysis to finish")
            } else {
                button
            };
            tray = tray.child(button);
        }
        if let Some(cancel) = &self.cancel {
            let cancel = Arc::clone(cancel);
            tray = tray.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(caption("Working…".into()).flex_1())
                    .child(
                        ui::button("cancel-cleanup", "Stop", Variant::Quiet, true, true).on_click(
                            cx.listener(move |workspace, _, _, cx| {
                                cancel.store(true, Ordering::Relaxed);
                                workspace.cleanup.status = Some(
                                    "Stopping after the current item; it will be recorded.".into(),
                                );
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        tray.children(self.status.clone().map(caption))
            .child(caption("Restore anytime from History".into()).text_center())
    }

    /// The right side of a History row for a moved item: its outcome, or Restore.
    pub(super) fn recovery_actions(
        &self,
        item: &CleanupItem,
        locked: bool,
        cx: &Context<Workspace>,
    ) -> Div {
        let id = item.id;
        let enabled = !self.busy && !locked;
        let actions = div().flex().flex_none().items_center().gap(px(6.));
        let chip = |label: &'static str, tone: Tone| {
            let tip = if item.message.is_empty() {
                item.state.label().to_string()
            } else {
                item.message.clone()
            };
            ui::with_tooltip(
                div()
                    .id(("recovery-state", id as u64))
                    .child(ui::tone_chip(label, tone)),
                tip,
            )
        };
        match item.state {
            CleanupState::Restored => actions.child(chip("Restored", Tone::Safe)),
            CleanupState::Recovered => actions.child(chip("Verified in place", Tone::Neutral)),
            CleanupState::Removed => actions.child(chip("Unqueued", Tone::Neutral)),
            CleanupState::Failed => actions.child(chip("Not moved", Tone::Danger)),
            CleanupState::Queued | CleanupState::Moving | CleanupState::Restoring => {
                actions.child(chip("In progress", Tone::Check))
            }
            CleanupState::Trashed | CleanupState::Attention => {
                let mut actions = if item.state == CleanupState::Attention {
                    actions.child(chip("Needs inspection", Tone::Check))
                } else {
                    actions
                };
                let verify = ui::with_tooltip(
                    ui::button(
                        ("reconcile-cleanup", id as u64),
                        "Verify",
                        Variant::Quiet,
                        enabled,
                        true,
                    ),
                    "Check whether the original is back in place, for example after restoring it from the Trash yourself",
                );
                actions = actions.child(if enabled {
                    verify.on_click(
                        cx.listener(move |workspace, _, _, cx| workspace.reconcile_cleanup(id, cx)),
                    )
                } else {
                    verify
                });
                if item.receipt.is_none() {
                    return actions;
                }
                if self.restore_confirm == Some(id) {
                    let restore = ui::with_tooltip(
                        ui::button(
                            ("restore-cleanup", id as u64),
                            "Restore to original place",
                            Variant::Primary,
                            enabled,
                            true,
                        ),
                        format!(
                            "Back to {}. An existing file there is never overwritten.",
                            item.entry.source.display()
                        ),
                    );
                    actions
                        .child(if enabled {
                            restore.on_click(cx.listener(move |workspace, _, _, cx| {
                                workspace.restore_cleanup(id, cx)
                            }))
                        } else {
                            restore
                        })
                        .child(
                            ui::button(
                                ("cancel-restore", id as u64),
                                "Cancel",
                                Variant::Ghost,
                                true,
                                true,
                            )
                            .on_click(cx.listener(
                                |workspace, _, _, cx| {
                                    workspace.cleanup.restore_confirm = None;
                                    cx.notify();
                                },
                            )),
                        )
                } else {
                    let restore = ui::button(
                        ("review-restore", id as u64),
                        "Restore",
                        Variant::Ghost,
                        enabled,
                        true,
                    );
                    actions.child(if enabled {
                        restore.on_click(cx.listener(move |workspace, _, _, cx| {
                            workspace.cleanup.restore_confirm = Some(id);
                            cx.notify();
                        }))
                    } else {
                        restore
                    })
                }
            }
        }
    }
}

impl Workspace {
    /// Checks each `(source, keeper)` against the saved scan and adds it to the queue.
    /// Nothing moves; items that fail their checks are reported and left out.
    /// Queues items you picked by hand, such as similar images: any indexed file qualifies,
    /// as with Move to Trash in Space, and the move is still confirmed and rechecked.
    pub(super) fn queue_picked(
        &mut self,
        scan: SavedScan,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.queue_items(
            scan,
            paths.into_iter().map(|path| (path, None)).collect(),
            QueueMode::Picked,
            cx,
        );
    }

    /// Queues items Claude suggested through the remote. Exact duplicates are checked with
    /// their kept copy; anything else is queued as a finding if it is one, otherwise as an
    /// indexed item, as when you pick it yourself. Nothing moves until Move to Trash.
    pub(super) fn queue_suggested(
        &mut self,
        scan: SavedScan,
        items: Vec<(PathBuf, Option<PathBuf>)>,
        cx: &mut Context<Self>,
    ) {
        self.queue_items(scan, items, QueueMode::Suggested, cx);
    }

    pub(super) fn queue_cleanup(
        &mut self,
        scan: SavedScan,
        items: Vec<(PathBuf, Option<PathBuf>)>,
        cx: &mut Context<Self>,
    ) {
        self.queue_items(scan, items, QueueMode::Findings, cx);
    }

    /// Checks and queues `items` as `mode` allows.
    fn queue_items(
        &mut self,
        scan: SavedScan,
        items: Vec<(PathBuf, Option<PathBuf>)>,
        mode: QueueMode,
        cx: &mut Context<Self>,
    ) {
        if items.is_empty()
            || self.cleanup.busy
            || self.scan.active.is_some()
            || self.scan.choosing_folder
            || self.exclusion_settings_busy()
        {
            return;
        }
        self.cleanup.busy = true;
        self.cleanup.confirm = false;
        self.cleanup.status = Some("Checking before queueing…".into());
        let cancel = Arc::new(AtomicBool::new(false));
        self.cleanup.cancel = Some(cancel.clone());
        self.cleanup.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut store = storage::open()?;
                    let total = items.len();
                    let mut refused = Vec::new();
                    for (source, keeper) in items {
                        cleanup_engine::cancelled(&cancel)?;
                        let chosen = || {
                            job::prepare_chosen(&store, &scan, &source, &cancel)
                                .map(|(entry, _)| entry)
                        };
                        let prepared = match mode {
                            QueueMode::Picked => chosen(),
                            QueueMode::Findings => {
                                job::prepare(&store, &scan, &source, keeper.as_deref(), &cancel)
                            }
                            QueueMode::Suggested if keeper.is_some() => {
                                job::prepare(&store, &scan, &source, keeper.as_deref(), &cancel)
                            }
                            // A copy in a duplicate group always needs its kept copy, so
                            // the picked-item route never queues every copy of a file.
                            QueueMode::Suggested => match store
                                .cleanup_duplicate(scan.id, &source)
                                .map_err(std::io::Error::other)?
                            {
                                Some(_) => Err(std::io::Error::other(
                                    "This file has exact copies; name the copy that stays as keeper",
                                )),
                                None => job::prepare(&store, &scan, &source, None, &cancel)
                                    .or_else(|_| chosen()),
                            },
                        };
                        let queued = prepared.and_then(|entry| {
                            cleanup_engine::cancelled(&cancel)?;
                            store.cleanup_session()?.enqueue(&entry)
                        });
                        if let Err(error) = queued {
                            refused.push(error.to_string());
                        }
                    }
                    Ok::<_, std::io::Error>(match refused.first() {
                        None => format!(
                            "Queued {}. Nothing has moved.",
                            super::scan::count(total as u64, "item")
                        ),
                        Some(first) => format!(
                            "Queued {} of {total}. Not queued: {first}",
                            total - refused.len()
                        ),
                    })
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| workspace.finish_cleanup(result, cx));
        }));
        cx.notify();
    }

    pub(super) fn remove_cleanup(&mut self, ids: Vec<i64>, cx: &mut Context<Self>) {
        if self.cleanup.busy || ids.is_empty() {
            return;
        }
        self.cleanup.busy = true;
        self.cleanup.confirm = false;
        self.cleanup.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut store = storage::open()?;
                    let mut session = store.cleanup_session()?;
                    for id in ids {
                        session.remove(id)?;
                    }
                    Ok::<_, std::io::Error>("Removed from the queue; nothing moved.".into())
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| workspace.finish_cleanup(result, cx));
        }));
    }

    pub(super) fn execute_cleanup(&mut self, cx: &mut Context<Self>) {
        if !self.cleanup.confirm
            || self.cleanup.busy
            || self.scan.active.is_some()
            || self.scan.choosing_folder
            || self.exclusion_settings_busy()
        {
            return;
        }
        let ids: Vec<_> = self.cleanup.queue.iter().map(|item| item.id).collect();
        self.cleanup.busy = true;
        self.cleanup.confirm = false;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cleanup.cancel = Some(cancel.clone());
        self.cleanup.status = Some("Revalidating the confirmed queue…".into());
        self.cleanup.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    let result = job::execute(
                        &mut storage::open()?,
                        &ids,
                        &NativeTrash,
                        &cancel,
                        |_, _| {},
                    )?;
                    Ok(format!(
                        "{} moved; {} failed or need inspection. {}",
                        result.moved,
                        result.failed,
                        if result.cancelled {
                            "Cancelled items remain queued."
                        } else {
                            "See Recovery History for each outcome."
                        }
                    ))
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.show_page(Page::Recovery);
                workspace.finish_cleanup(result, cx);
                workspace.refresh_after_move(cx);
            });
        }));
        cx.notify();
    }

    fn restore_cleanup(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.cleanup.busy
            || self.scan.active.is_some()
            || self.scan.choosing_folder
            || self.exclusion_settings_busy()
            || self.cleanup.restore_confirm != Some(id)
        {
            return;
        }
        self.cleanup.busy = true;
        self.cleanup.restore_confirm = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cleanup.cancel = Some(cancel.clone());
        self.cleanup.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    job::restore(&mut storage::open()?, id, &NativeTrash, &cancel)?;
                    Ok("Restored and verified at the original path.".into())
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.finish_cleanup(result, cx);
                workspace.refresh_after_move(cx);
            });
        }));
        cx.notify();
    }

    /// Moving or restoring changes what is on disk, so Clean up and the files table reload
    /// and leave out what is in the Trash.
    pub(super) fn refresh_after_move(&mut self, cx: &mut Context<Self>) {
        self.review.refresh(cx);
        if self.results.is_saved() {
            self.results.load_page(0, false, cx);
        }
    }

    fn finish_cleanup(&mut self, result: std::io::Result<String>, cx: &mut Context<Self>) {
        self.cleanup.busy = false;
        self.cleanup.cancel = None;
        self.cleanup.status =
            Some(result.unwrap_or_else(|error| format!("Cleanup / recovery: {error}")));
        self.cleanup.load(0, cx);
        cx.notify();
    }

    fn reconcile_cleanup(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.cleanup.busy
            || self.scan.active.is_some()
            || self.scan.choosing_folder
            || self.exclusion_settings_busy()
        {
            return;
        }
        self.cleanup.busy = true;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cleanup.cancel = Some(cancel.clone());
        self.cleanup.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    job::reconcile(&mut storage::open()?, id, &cancel)?;
                    Ok("Original location verified. No file was changed.".into())
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.finish_cleanup(result, cx);
                workspace.refresh_after_move(cx);
            });
        }));
        cx.notify();
    }
}
