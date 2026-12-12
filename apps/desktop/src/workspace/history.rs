//! Saved scans for the History tab, newest first, loaded a page at a time.

use gpui_kit::{
    AppContext as _, Context, Div, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Task, div, px,
};
use scan_store::SavedScan;

use super::ui::{self, Variant};
use super::{Page, Workspace, storage};

const PAGE_SIZE: u32 = 20;

/// Which History filter's menu is open.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FilterMenu {
    Folder,
    Type,
    From,
    To,
}

#[derive(Default)]
pub(super) struct History {
    /// Only scans of this root and items moved from inside it.
    pub(super) folder: Option<std::path::PathBuf>,
    /// Only moved items of this file type; scans have no type, so they hide.
    pub(super) file_type: Option<&'static str>,
    pub(super) menu: Option<FilterMenu>,
    /// The first and last month shown, as `year * 12 + month - 1`; either end may stay open.
    pub(super) from_month: Option<i32>,
    pub(super) to_month: Option<i32>,
    /// The tab's scroll position, for its back-to-top button.
    pub(super) scroll: gpui_kit::ScrollHandle,
    scans: Vec<SavedScan>,
    has_next: bool,
    pub(super) loading: bool,
    pub(super) error: Option<String>,
    request: Option<Task<()>>,
}

impl History {
    pub(super) fn scans(&self) -> &[SavedScan] {
        &self.scans
    }

    pub(super) fn has_more(&self) -> bool {
        self.has_next
    }

    /// Loads saved scans from `offset`. An offset above zero appends the next page.
    pub(super) fn load(&mut self, offset: u64, cx: &mut Context<Workspace>) {
        self.request.take();
        self.loading = true;
        self.error = None;
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move {
                    storage::open()?
                        .scans(PAGE_SIZE + 1, offset)
                        .map_err(std::io::Error::other)
                })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                let history = &mut workspace.history;
                history.loading = false;
                match result {
                    Ok(mut scans) => {
                        history.has_next = scans.len() > PAGE_SIZE as usize;
                        scans.truncate(PAGE_SIZE as usize);
                        if offset == 0 {
                            history.scans = scans;
                        } else {
                            history.scans.extend(scans);
                        }
                    }
                    Err(error) => history.error = Some(format!("Could not load history: {error}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Open and Scan again for one saved scan's History row.
    pub(super) fn scan_actions(scan: &SavedScan, can_scan: bool, cx: &Context<Workspace>) -> Div {
        let scan_to_open = scan.clone();
        let root_to_scan = scan.root.clone();
        let again = ui::button(
            ("scan-again", scan.id as u64),
            "Scan again",
            Variant::Ghost,
            can_scan,
            true,
        );
        div()
            .flex()
            .flex_none()
            .gap(px(6.))
            .child(
                ui::button(
                    ("open-saved-scan", scan.id as u64),
                    "Open",
                    Variant::Ghost,
                    true,
                    true,
                )
                .on_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.results.open_saved(scan_to_open.clone(), cx);
                    workspace.show_page(Page::Results);
                    cx.notify();
                })),
            )
            .child(if can_scan {
                again.on_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.scan_again(root_to_scan.clone(), cx);
                }))
            } else {
                again
            })
    }
}
