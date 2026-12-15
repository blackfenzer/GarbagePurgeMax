mod clean_tab;
mod cleanup;
mod clinical;
mod exclusions;
mod history;
mod history_tab;
mod logo;
mod open_file;
mod overview;
mod preferences;
mod remote;
mod results;
mod review;
mod scan;
mod space_map;
mod space_tab;
mod storage;
mod terms;
mod theme;
mod trash;
mod ui;
#[cfg(feature = "ui-smoke")]
pub(crate) mod ui_smoke;
mod update;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Subscription, Task, Window, div, px,
};

gpui_kit::actions!(
    clinical,
    [
        /// Moves the keyboard to the top bar's file search (⌘K, Ctrl K elsewhere).
        FocusSearch
    ]
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Overview,
    SpaceMap,
    Results,
    History,
    Review,
    Cleanup,
    Recovery,
}

pub(crate) struct Workspace {
    page: Page,
    exclusions: exclusions::Exclusions,
    results: results::Results,
    scan: scan::ScanSession,
    history: history::History,
    overview: overview::SavedOverview,
    review: review::Review,
    cleanup: cleanup::Cleanup,
    space_map: space_map::SpaceMap,
    preferences: preferences::Preferences,
    /// The Move to Trash dialog, drawn over the tabs while open.
    trash: Option<trash::TrashPrompt>,
    update: update::UpdateCheck,
    /// The open inspection tab.
    tab: clinical::Tab,
    /// The tab open before it, which the top bar's pill slides from.
    previous_tab: clinical::Tab,
    /// Whether the Settings dialog is open.
    settings_open: bool,
    /// Whether the "How it works" popover under the ⓘ button is open.
    info_open: bool,
    /// A short message at the bottom of the window, such as finished analysis.
    toast: Option<Toast>,
    /// Hides `toast` after `TOAST_SECONDS`; replaced by each new toast.
    toast_timer: Option<Task<()>>,
    /// Keeps key bindings such as `FocusSearch` reachable when no field has focus.
    focus: FocusHandle,
    /// The top bar's search on the Clean up tab; Space's lives in `results`.
    clean_search: Entity<InputState>,
    /// The top bar's search on the History tab.
    history_search: Entity<InputState>,
    _searches: Vec<Subscription>,
    /// The item Claude is pointing at in the Space tab and what it says about it.
    ai_tour: Option<(std::path::PathBuf, String)>,
    /// The running Claude connection, while Settings has it on; dropping it stops it.
    claude_remote: Option<Task<()>>,
    /// Why the Claude connection could not open.
    claude_remote_error: Option<String>,
}

/// How long a toast stays up unless dismissed or followed.
const TOAST_SECONDS: u64 = 6;

struct Toast {
    message: String,
    /// A button that opens a page: its label and the page.
    action: Option<(&'static str, Page)>,
    /// Which toast this is, so each one eases in afresh and a late timer cannot hide a
    /// newer one.
    serial: usize,
    /// Set while it eases out, just before it is removed.
    leaving: bool,
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Space shows the map beside the file table, so it follows the scan open there.
        if self.tab == clinical::Tab::Space
            && self.space_map.scan_id() != self.results.saved_scan().map(|scan| scan.id)
        {
            let scan = self.results.saved_scan().cloned();
            self.space_map.open(scan, cx);
        }
        div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(|workspace, _: &FocusSearch, window, cx| {
                let search = workspace.search_input().read(cx).focus_handle(cx);
                window.focus(&search, cx);
            }))
            // The app's Root sets this too; repeating it here keeps offscreen smoke windows,
            // which have no Root, in the theme's font.
            .font_family(cx.theme().font_family.clone())
            .text_size(px(14.))
            .text_color(ui::color(ui::INK))
            .child(clinical::render(self, window, cx))
            // At most one dialog: the terms until accepted, Move to Trash, a file's details,
            // or Settings.
            .children(
                self.terms_overlay(cx)
                    .or_else(|| self.trash_overlay(cx))
                    .or_else(|| self.results.detail_modal(cx))
                    .or_else(|| self.settings_overlay(cx)),
            )
            .children(self.toast_view(cx))
    }
}

impl Workspace {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut workspace = Self::build(window, cx);
        // The headless smoke run drives `handle_remote` directly instead.
        workspace.sync_claude_remote(window, cx);
        workspace
    }

    fn build(window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::apply(cx);
        let mut overview = overview::SavedOverview::default();
        overview.load(cx);
        // The Clean up tab's tray shows the queue from the start.
        let mut cleanup = cleanup::Cleanup::default();
        cleanup.load(0, cx);
        let preferences = preferences::Preferences::load();
        let mut results = results::Results::new(window, cx);
        results.set_columns(&preferences.file_columns(), cx);
        // Each tab keeps its own search, so typing on one never changes another.
        let clean_search = cx.new(|cx| InputState::new(window, cx).placeholder("Find in Clean up"));
        let history_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find in History"));
        let searches = vec![
            cx.subscribe(&clean_search, |workspace, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value().to_string();
                    workspace.review.set_search(&query, cx);
                    cx.notify();
                }
            }),
            cx.subscribe(&history_search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            space_map: space_map::SpaceMap::new(window, cx),
            preferences,
            page: Page::default(),
            exclusions: exclusions::Exclusions::load(cx),
            results,
            scan: scan::ScanSession::default(),
            history: history::History::default(),
            overview,
            review: review::Review::default(),
            cleanup,
            trash: None,
            update: update::UpdateCheck::default(),
            tab: clinical::Tab::default(),
            previous_tab: clinical::Tab::default(),
            settings_open: false,
            info_open: false,
            toast: None,
            toast_timer: None,
            focus: {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                focus
            },
            clean_search,
            history_search,
            _searches: searches,
            ai_tour: None,
            claude_remote: None,
            claude_remote_error: None,
        }
    }

    /// The top bar's search for the open tab.
    fn search_input(&self) -> &Entity<InputState> {
        match self.tab {
            clinical::Tab::Space => self.results.search_input(),
            clinical::Tab::CleanUp => &self.clean_search,
            clinical::Tab::History => &self.history_search,
        }
    }

    /// Shows or hides one file-table column and saves the choice.
    fn toggle_file_column(&mut self, column: results::FileColumn, cx: &mut Context<Self>) {
        let mut shown = self.results.columns(cx);
        if let Some(position) = shown.iter().position(|shown| *shown == column) {
            shown.remove(position);
        } else {
            shown.push(column);
        }
        self.set_file_columns(&shown, cx);
    }

    /// Shows exactly these file-table columns (Name always stays) and saves the choice.
    fn set_file_columns(&mut self, shown: &[results::FileColumn], cx: &mut Context<Self>) {
        self.results.set_columns(shown, cx);
        let mask = preferences::columns_mask(&self.results.columns(cx));
        self.change_preferences(cx, |preferences| preferences.file_columns = mask);
    }

    /// Whether a scan, analysis or settings change is running, so cleanup must wait.
    fn cleanup_blocked(&self) -> bool {
        self.scan.active.is_some()
            || self.scan.analysis.is_some()
            || self.scan.choosing_folder
            || self.exclusion_settings_busy()
    }

    /// Applies a preference change and saves it for the next launch.
    fn change_preferences(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut preferences::Preferences),
    ) {
        change(&mut self.preferences);
        self.preferences.save();
        cx.notify();
    }

    /// Makes `page` current and opens the tab that shows it. Call `load_page` too when it
    /// needs data.
    fn show_page(&mut self, page: Page) {
        self.page = page;
        self.tab = clinical::Tab::of(page);
    }

    /// Shows `message` at the bottom of the window for `TOAST_SECONDS`, with an optional
    /// button that opens a page.
    fn show_toast(
        &mut self,
        message: String,
        action: Option<(&'static str, Page)>,
        cx: &mut Context<Self>,
    ) {
        let serial = self.toast.as_ref().map_or(0, |toast| toast.serial + 1);
        self.toast = Some(Toast {
            message,
            action,
            serial,
            leaving: false,
        });
        self.toast_timer = Some(cx.spawn(async move |workspace, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(TOAST_SECONDS))
                .await;
            let _ = workspace.update(cx, |workspace, cx| workspace.hide_toast(serial, cx));
        }));
        cx.notify();
    }

    /// Eases toast `serial` out, then removes it.
    fn hide_toast(&mut self, serial: usize, cx: &mut Context<Self>) {
        let Some(toast) = self.toast.as_mut().filter(|toast| toast.serial == serial) else {
            return;
        };
        toast.leaving = true;
        self.toast_timer = Some(cx.spawn(async move |workspace, cx| {
            cx.background_executor().timer(ui::MOTION).await;
            let _ = workspace.update(cx, |workspace, cx| {
                if workspace
                    .toast
                    .as_ref()
                    .is_some_and(|toast| toast.serial == serial)
                {
                    workspace.toast = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    /// Loads what `page` shows when it is opened.
    fn load_page(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::History => self.history.load(0, cx),
            Page::Review => {
                let scan = self.results.saved_scan().cloned();
                self.review.open(scan, cx);
            }
            Page::Overview => self.overview.load(cx),
            Page::SpaceMap => {
                let scan = self.results.saved_scan().cloned();
                self.space_map.open(scan, cx);
            }
            Page::Results => {}
            Page::Cleanup | Page::Recovery => self.cleanup.load(0, cx),
        }
        cx.notify();
    }
}
