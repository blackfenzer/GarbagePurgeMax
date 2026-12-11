//! Move to Trash from Files, Tree and Space Map. The item is inspected first; a folder's
//! contents are listed so you can see what goes with it. One confirmation then records the
//! item in the cleanup journal and moves it, so it appears in Recovery History for restore.

use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use cleanup_engine::{FolderContents, NativeTrash};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, Task, Window,
    div, px,
};
use scan_engine::{RiskTier, assess_risk};
use scan_store::{QueueEntry, SavedScan};

use super::ui::{self, Tone, Variant, color};
use super::{Page, Workspace, cleanup, scan::format_bytes, storage};

enum Stage {
    Inspecting,
    Ready {
        entry: Box<QueueEntry>,
        contents: Option<FolderContents>,
    },
    Moving,
    Finished {
        moved: bool,
        message: String,
    },
}

pub(super) struct TrashPrompt {
    path: PathBuf,
    stage: Stage,
    cancel: Arc<AtomicBool>,
    _task: Option<Task<()>>,
}

impl Drop for TrashPrompt {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Workspace {
    /// Opens the Move to Trash dialog for `path` and starts inspecting it in the background.
    pub(super) fn ask_trash(&mut self, scan: SavedScan, path: PathBuf, cx: &mut Context<Self>) {
        let cancel = Arc::new(AtomicBool::new(false));
        let blocked = self.cleanup.busy
            || self.scan.active.is_some()
            || self.scan.analysis.is_some()
            || self.scan.choosing_folder
            || self.exclusion_settings_busy();
        let mut prompt = TrashPrompt {
            path: path.clone(),
            stage: Stage::Inspecting,
            cancel: Arc::clone(&cancel),
            _task: None,
        };
        if blocked {
            prompt.stage = Stage::Finished {
                moved: false,
                message:
                    "Wait for the current scan, analysis or cleanup to finish, then try again."
                        .into(),
            };
        } else {
            prompt._task = Some(cx.spawn(async move |workspace, cx| {
                let result = cx
                    .background_spawn(async move {
                        cleanup::job::prepare_chosen(&storage::open()?, &scan, &path, &cancel)
                    })
                    .await;
                let _ = workspace.update(cx, |workspace, cx| {
                    if let Some(prompt) = &mut workspace.trash {
                        prompt.stage = match result {
                            Ok((entry, contents)) => Stage::Ready {
                                entry: Box::new(entry),
                                contents,
                            },
                            Err(error) => Stage::Finished {
                                moved: false,
                                message: format!("Can't move this item: {error}"),
                            },
                        };
                        cx.notify();
                    }
                });
            }));
        }
        self.trash = Some(prompt);
        cx.notify();
    }

    fn confirm_trash(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = &mut self.trash else {
            return;
        };
        let Stage::Ready { entry, .. } = std::mem::replace(&mut prompt.stage, Stage::Moving) else {
            return;
        };
        let cancel = Arc::clone(&prompt.cancel);
        self.cleanup.busy = true;
        prompt._task = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    let mut store = storage::open()?;
                    let outcome =
                        cleanup::job::execute_chosen(&mut store, &entry, &NativeTrash, &cancel)?;
                    if outcome.moved == 1 {
                        return Ok((
                            true,
                            "Moved to Trash. Restore it from History; scan again to refresh sizes."
                                .to_string(),
                        ));
                    }
                    // The journal holds the reason the move was refused.
                    let reason = store
                        .cleanup_items(false, 1, 0)?
                        .into_iter()
                        .next()
                        .map_or_else(String::new, |item| item.message);
                    Ok::<_, std::io::Error>((false, format!("Not moved. {reason}")))
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.cleanup.busy = false;
                workspace.cleanup.load(0, cx);
                workspace.refresh_after_move(cx);
                if let Some(prompt) = &mut workspace.trash {
                    let (moved, message) =
                        result.unwrap_or_else(|error| (false, format!("Not moved: {error}")));
                    prompt.stage = Stage::Finished { moved, message };
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The previewed folder's file count, or the dialog's message when it is not ready.
    #[cfg(feature = "ui-smoke")]
    pub(super) fn trash_preview(&self) -> Result<Option<u64>, String> {
        match self.trash.as_ref().map(|prompt| &prompt.stage) {
            Some(Stage::Ready { contents, .. }) => {
                Ok(contents.as_ref().map(|contents| contents.files))
            }
            Some(Stage::Finished { message, .. }) => Err(message.clone()),
            _ => Err("not ready".into()),
        }
    }

    /// The dialog over the whole window, or nothing when it is closed.
    pub(super) fn trash_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let prompt = self.trash.as_ref()?;
        let name = prompt.path.file_name().map_or_else(
            || prompt.path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let close_listener = || {
            cx.listener(
                |workspace: &mut Workspace, _: &ClickEvent, _: &mut Window, cx| {
                    workspace.trash = None;
                    cx.notify();
                },
            )
        };
        let cancel = || {
            ui::button("trash-close", "Cancel", Variant::Ghost, true, true)
                .on_click(close_listener())
        };
        let note = |text: String| {
            div()
                .text_size(px(13.))
                .text_color(color(ui::MUTED))
                .child(text)
        };

        let mut body = div().flex().flex_col().gap(px(12.));
        let mut footer = div().flex().gap(px(8.));
        match &prompt.stage {
            Stage::Inspecting => {
                body = body.child(note("Checking the item and listing what is inside…".into()));
                footer = footer.child(cancel());
            }
            Stage::Moving => body = body.child(note("Moving to Trash…".into())),
            Stage::Finished { moved, message } => {
                body = body.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .child(
                            div()
                                .flex_none()
                                .pt(px(2.))
                                .text_color(color(if *moved { 0x067647 } else { 0xb54708 }))
                                .child(Icon::new(if *moved {
                                    IconName::CircleCheck
                                } else {
                                    IconName::TriangleAlert
                                })),
                        )
                        .child(div().flex_1().min_w(px(0.)).child(message.clone())),
                );
                if *moved {
                    footer = footer.child(
                        ui::button(
                            "trash-open-recovery",
                            "Open History",
                            Variant::Ghost,
                            true,
                            true,
                        )
                        .on_click(cx.listener(|workspace, _, _, cx| {
                            workspace.trash = None;
                            workspace.show_page(Page::Recovery);
                            workspace.load_page(Page::Recovery, cx);
                        })),
                    );
                }
                footer = footer.child(
                    ui::button("trash-done", "Close", Variant::Primary, true, true)
                        .on_click(close_listener()),
                );
            }
            Stage::Ready { entry, contents } => {
                let risk = assess_risk(&entry.source, false);
                let mut facts = div()
                    .flex()
                    .gap(px(8.))
                    .child(ui::stat("Size", format_bytes(entry.proof.logical_bytes)));
                facts = match contents {
                    Some(contents) => facts
                        .child(ui::stat("Files", contents.files.to_string()))
                        .child(ui::stat("Folders", contents.folders.to_string())),
                    None => facts.child(ui::stat(
                        "Kind",
                        if entry.proof.directory {
                            "Empty folder"
                        } else {
                            "File"
                        },
                    )),
                };
                let tone = match risk.tier {
                    RiskTier::Protected => Tone::Danger,
                    RiskTier::High => Tone::Check,
                    RiskTier::Unknown => Tone::Neutral,
                    RiskTier::Low => Tone::Safe,
                };
                body = body.child(facts).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(ui::tone_chip(risk.tier.label(), tone))
                        .child(ui::info_hint("trash-risk", risk.reason)),
                );
                if let Some(contents) = contents
                    .as_ref()
                    .filter(|contents| !contents.largest.is_empty())
                {
                    body =
                        body.child(ui::caption("Largest inside")).child(
                            ui::card().flex().flex_col().overflow_hidden().children(
                                contents.largest.iter().enumerate().map(
                                    |(index, (path, bytes))| {
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .px(px(12.))
                                            .py(px(7.))
                                            .when(index > 0, |row| {
                                                row.border_t_1().border_color(color(ui::ROW_LINE))
                                            })
                                            .text_xs()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.))
                                                    .text_color(color(ui::TEXT))
                                                    .text_ellipsis()
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .child(path.display().to_string()),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_color(color(ui::MUTED))
                                                    .child(format_bytes(*bytes)),
                                            )
                                    },
                                ),
                            ),
                        );
                }
                if let Some(contents) = contents {
                    if contents.links > 0 {
                        body = body.child(ui::caption(format!(
                            "{} links move as links; what they point to stays.",
                            contents.links
                        )));
                    }
                    if contents.read_only > 0 {
                        body = body.child(ui::caption(format!(
                            "{} read-only items inside.",
                            contents.read_only
                        )));
                    }
                }
                body = body.child(ui::caption(
                    "Restore it anytime from History. If it changes before moving, nothing moves.",
                ));
                footer = footer.child(cancel()).child(
                    ui::button(
                        "trash-confirm",
                        "Move to Trash",
                        Variant::Primary,
                        true,
                        true,
                    )
                    .on_click(cx.listener(|workspace, _, _, cx| workspace.confirm_trash(cx))),
                );
            }
        }

        let is_folder =
            matches!(&prompt.stage, Stage::Ready { entry, .. } if entry.proof.directory);
        let item = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                gpui_kit::img(crate::file_icons::icon_path(
                    prompt.path.file_name().unwrap_or(prompt.path.as_os_str()),
                    is_folder,
                ))
                .size(px(24.))
                .flex_none(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(div().font_weight(FontWeight::MEDIUM).child(name))
                    .child(
                        div()
                            .text_xs()
                            .text_color(color(ui::MUTED))
                            .child(prompt.path.display().to_string()),
                    ),
            );
        // Closing mid-move would hide the outcome, so the × appears only when it is safe.
        let close = if matches!(prompt.stage, Stage::Moving) {
            div().id("trash-dialog-close")
        } else {
            ui::close_button("trash-dialog-close").on_click(close_listener())
        };
        Some(ui::modal(
            "trash-dialog",
            "Move to Trash?",
            480.,
            div().flex().flex_col().gap(px(16.)).child(item).child(body),
            Some(footer.into_any_element()),
            close,
        ))
    }
}
