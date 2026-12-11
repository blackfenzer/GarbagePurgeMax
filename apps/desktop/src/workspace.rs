mod cleanup;
mod clinical;
mod deck;
mod exclusions;
mod history;
mod open_file;
mod overview;
mod preferences;
mod results;
mod review;
mod scan;
mod space_map;
mod storage;
mod terms;
mod theme;
mod trash;
#[cfg(feature = "ui-smoke")]
pub(crate) mod ui_smoke;
mod update;

use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenuItem},
    sidebar::{Sidebar, SidebarFooter, SidebarGroup, SidebarHeader, SidebarMenu, SidebarMenuItem},
};
use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Task, Window, div,
    px,
};
use theme::AppTheme;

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
    theme: AppTheme,
    /// The pages shown in Amber Deck's left and right panels. `show_page` keeps them in step
    /// with `page`, so navigation lands in whichever panel hosts the page.
    deck_left: Page,
    deck_right: Page,
    preferences: preferences::Preferences,
    /// The Move to Trash dialog, drawn over either layout while open.
    trash: Option<trash::TrashPrompt>,
    update: update::UpdateCheck,
    /// Clinical's open inspection tab.
    tab: clinical::Tab,
    /// Whether Clinical's Settings dialog is open.
    settings_open: bool,
    /// A short message at the bottom of either layout, such as finished analysis.
    toast: Option<Toast>,
    /// Hides `toast` after `TOAST_SECONDS`; replaced by each new toast.
    toast_timer: Option<Task<()>>,
}

/// How long a toast stays up unless dismissed or followed.
const TOAST_SECONDS: u64 = 12;

struct Toast {
    message: String,
    /// A button that opens a page: its label and the page.
    action: Option<(&'static str, Page)>,
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = self.layout(cx);
        div()
            .relative()
            .size_full()
            // The app's Root sets this too; repeating it here keeps offscreen smoke windows,
            // which have no Root, in the theme's font.
            .font_family(cx.theme().font_family.clone())
            .child(layout)
            // At most one dialog: the terms until accepted, Move to Trash, or a file's details.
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
    fn layout(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let shows_map = self.theme == AppTheme::AmberDeck
            || (self.theme == AppTheme::Clinical && self.tab == clinical::Tab::Space);
        // Amber Deck and Clinical's Space tab show Space Map beside the file table, so it
        // follows the scan open in Scan Results.
        if shows_map && self.space_map.scan_id() != self.results.saved_scan().map(|scan| scan.id) {
            let scan = self.results.saved_scan().cloned();
            self.space_map.open(scan, cx);
        }
        match self.theme {
            AppTheme::AmberDeck => return deck::render(self, cx).into_any_element(),
            AppTheme::Clinical => return clinical::render(self, cx).into_any_element(),
            AppTheme::Workbench => {}
        }
        let menu = SidebarMenu::new()
            .child(self.navigation_item(Page::Overview, "Overview", IconName::LayoutDashboard, cx))
            .child(self.navigation_item(Page::SpaceMap, "Space Map", IconName::ChartPie, cx))
            .child(self.navigation_item(Page::Results, "Scan Results", IconName::FolderOpen, cx))
            .child(self.navigation_item(Page::Review, "Review", IconName::Copy, cx))
            .child(self.navigation_item(Page::History, "Scan History", IconName::Calendar, cx))
            .child(self.navigation_item(Page::Cleanup, "Cleanup Queue", IconName::FolderOpen, cx))
            .child(self.navigation_item(
                Page::Recovery,
                "Recovery History",
                IconName::Calendar,
                cx,
            ));

        div()
            .flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                Sidebar::new("workspace-sidebar")
                    .w(px(184.0))
                    .header(
                        SidebarHeader::new().child(div().font_semibold().child("Storage Clinic")),
                    )
                    .child(SidebarGroup::new("Storage").child(menu))
                    .footer(self.theme_switch(cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(self.page_view(self.page, cx)),
            )
            .into_any_element()
    }
}

impl Workspace {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = AppTheme::saved();
        theme.apply(cx);
        let mut overview = overview::SavedOverview::default();
        overview.load(cx);
        // The Amber Deck footer shows the queue from the start.
        let mut cleanup = cleanup::Cleanup::default();
        cleanup.load(0, cx);
        let preferences = preferences::Preferences::load();
        let mut results = results::Results::new(window, cx);
        results.set_columns(&preferences.file_columns(), cx);
        Self {
            space_map: space_map::SpaceMap::new(window, cx),
            theme,
            deck_left: Page::SpaceMap,
            deck_right: Page::Results,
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
            settings_open: false,
            toast: None,
            toast_timer: None,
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

    /// One page's content. Both layouts show pages through this.
    fn page_view(&self, page: Page, cx: &Context<Self>) -> AnyElement {
        let cleanup_blocked = self.scan.active.is_some()
            || self.scan.analysis.is_some()
            || self.scan.choosing_folder
            || self.exclusion_settings_busy();
        match page {
            Page::Overview => overview::render(self, cx).into_any_element(),
            Page::SpaceMap => self.space_map.render(cx).into_any_element(),
            Page::Results => self
                .results
                .render(
                    self.scan.report.as_ref(),
                    self.theme == AppTheme::AmberDeck,
                    cx,
                )
                .into_any_element(),
            Page::History => self
                .history
                .render(self.can_start_scan(), cx)
                .into_any_element(),
            Page::Review => self.review.render(cx).into_any_element(),
            Page::Cleanup => self
                .cleanup
                .render(false, cleanup_blocked, cx)
                .into_any_element(),
            Page::Recovery => self
                .cleanup
                .render(true, cleanup_blocked, cx)
                .into_any_element(),
        }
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

    /// Makes `page` current in both layouts. In Amber Deck it opens in the panel that hosts
    /// it; Space Map opens as the left panel's map. Call `load_page` too when it needs data.
    fn show_page(&mut self, page: Page) {
        self.page = page;
        self.tab = clinical::Tab::of(page);
        if deck::LEFT_TABS.iter().any(|(left, _, _)| *left == page) {
            self.deck_left = page;
        } else {
            self.deck_right = page;
        }
    }

    /// Shows `message` at the bottom of the window for `TOAST_SECONDS`, with an optional
    /// button that opens a page.
    fn show_toast(
        &mut self,
        message: String,
        action: Option<(&'static str, Page)>,
        cx: &mut Context<Self>,
    ) {
        self.toast = Some(Toast { message, action });
        self.toast_timer = Some(cx.spawn(async move |workspace, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(TOAST_SECONDS))
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.toast = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn toast_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let theme = cx.theme();
        let close = |workspace: &mut Self, cx: &mut Context<Self>| {
            workspace.toast = None;
            workspace.toast_timer = None;
            cx.notify();
        };
        let card = div()
            .flex()
            .items_center()
            .gap_3()
            .pl_4()
            .pr_2()
            .py_2()
            .rounded(px(10.0))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .shadow_lg()
            .child(toast.message.clone())
            .children(toast.action.map(|(label, page)| {
                Button::new("toast-action")
                    .small()
                    .primary()
                    .label(label)
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.show_page(page);
                        close(workspace, cx);
                    }))
            }))
            .child(
                Button::new("toast-dismiss")
                    .small()
                    .ghost()
                    .label("Dismiss")
                    .on_click(cx.listener(move |workspace, _, _, cx| close(workspace, cx))),
            );
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(24.0))
                .flex()
                .justify_center()
                .child(card)
                .into_any_element(),
        )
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

    /// The theme choices, stacked in the sidebar or in a row in Amber Deck's top bar.
    /// A small swatch button for the current theme; clicking it opens a menu of themes.
    /// `stacked` is the Workbench sidebar, where the menu opens upward.
    fn theme_buttons(&self, stacked: bool, cx: &Context<Self>) -> impl IntoElement {
        let workspace = cx.entity().downgrade();
        let current = self.theme;
        let anchor = if stacked {
            gpui_kit::Anchor::BottomLeft
        } else {
            gpui_kit::Anchor::TopRight
        };
        Button::new("theme-picker")
            .ghost()
            .small()
            .child(current.swatch(cx))
            .tooltip(format!("Theme: {}", current.label()))
            .dropdown_menu_with_anchor(anchor, move |mut menu, _, _| {
                for theme in AppTheme::ALL {
                    let workspace = workspace.clone();
                    menu = menu.item(
                        PopupMenuItem::element(move |_, cx| {
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(theme.swatch(cx))
                                .child(theme.label())
                        })
                        .checked(theme == current)
                        .on_click(move |_, _, cx| {
                            let _ = workspace.update(cx, |workspace, cx| {
                                workspace.theme = theme;
                                theme.apply(cx);
                                cx.notify();
                            });
                        }),
                    );
                }
                menu
            })
    }

    fn theme_switch(&self, cx: &Context<Self>) -> SidebarFooter {
        SidebarFooter::new()
            .flex_col()
            .items_start()
            .child(self.update.button(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Theme"),
                    )
                    .child(self.theme_buttons(true, cx)),
            )
    }

    fn navigation_item(
        &self,
        page: Page,
        label: &'static str,
        icon: IconName,
        cx: &Context<Self>,
    ) -> SidebarMenuItem {
        SidebarMenuItem::new(label)
            .icon(icon)
            .active(self.page == page)
            .on_click(cx.listener(move |workspace, _, _, cx| {
                workspace.show_page(page);
                workspace.load_page(page, cx);
            }))
    }
}
