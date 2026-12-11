//! Clinical: a white top bar with three inspection tabs (Space, Clean up, History) that
//! each gather the pages for one job, and a Settings dialog for set-and-forget options.

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, img, linear_color_stop, linear_gradient, px,
    rgb,
};

use super::{Page, Workspace, overview, trash};

/// One inspection job. Each tab shows every page that job needs side by side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    /// Where space goes: disk, Space Map and the file table.
    #[default]
    Space,
    /// What can go: Review's findings beside the cleanup queue.
    CleanUp,
    /// What happened: scans beside moves and restores.
    History,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Space, Self::CleanUp, Self::History];

    fn label(self) -> &'static str {
        match self {
            Self::Space => "Space",
            Self::CleanUp => "Clean up",
            Self::History => "History",
        }
    }

    /// The pages this tab shows, which `load_page` fills when the tab opens.
    pub(super) fn pages(self) -> &'static [Page] {
        match self {
            Self::Space => &[Page::SpaceMap, Page::Results],
            Self::CleanUp => &[Page::Review, Page::Cleanup],
            Self::History => &[Page::History, Page::Recovery],
        }
    }

    /// The tab that shows `page`; Overview's parts live on Space and in Settings.
    pub(super) fn of(page: Page) -> Self {
        Self::ALL
            .into_iter()
            .find(|tab| tab.pages().contains(&page))
            .unwrap_or_default()
    }
}

/// Space Map's height inside the scrolling Space tab: its treemap, list and inspector
/// scroll inside it, and the file table below keeps its own scroll.
const SPACE_MAP_HEIGHT: f32 = 640.;
/// The queue and recovery lists' width beside Review and Scan History.
const SIDE_WIDTH: f32 = 400.;

pub(super) fn render(workspace: &Workspace, cx: &Context<Workspace>) -> Div {
    let theme = cx.theme();
    let body: AnyElement = match workspace.tab {
        Tab::Space => div()
            .id("clinical-space")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_4()
                            .child(overview::narrow(overview::disk_card(workspace, cx)))
                            .child(overview::wide(overview::types_card(workspace, cx))),
                    )
                    .child(
                        framed(cx)
                            .h(px(SPACE_MAP_HEIGHT))
                            .child(workspace.page_view(Page::SpaceMap, cx)),
                    )
                    .child(framed(cx).child(workspace.results.render(
                        workspace.scan.report.as_ref(),
                        true,
                        cx,
                    ))),
            )
            .into_any_element(),
        tab => {
            let [main, side] = tab.pages() else {
                unreachable!("each tab has two pages")
            };
            div()
                .flex()
                .size_full()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .h_full()
                        .child(workspace.page_view(*main, cx)),
                )
                .child(
                    div()
                        .w(px(SIDE_WIDTH))
                        .flex_none()
                        .h_full()
                        .border_l_1()
                        .border_color(theme.border)
                        .bg(theme.sidebar)
                        .child(workspace.page_view(*side, cx)),
                )
                .into_any_element()
        }
    };
    div()
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .child(top_bar(workspace, cx))
        .child(div().flex_1().min_h(px(0.)).child(body))
}

/// A hairline-bordered, rounded frame that clips its page to the corners.
fn framed(cx: &Context<Workspace>) -> Div {
    div()
        .w_full()
        .rounded(px(14.))
        .border_1()
        .border_color(cx.theme().border)
        .overflow_hidden()
}

fn top_bar(workspace: &Workspace, cx: &Context<Workspace>) -> Div {
    let theme = cx.theme();
    let (heading, description) = overview::scan_status(workspace);
    let mut tabs = div()
        .flex()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(10.))
        .bg(theme.muted);
    for tab in Tab::ALL {
        let active = workspace.tab == tab;
        tabs = tabs.child(
            div()
                .id(("clinical-tab", tab as usize))
                .px_3()
                .py_1()
                .rounded(px(8.))
                .text_sm()
                .font_medium()
                .cursor_pointer()
                .map(|button| {
                    if active {
                        button
                            .bg(theme.background)
                            .text_color(theme.foreground)
                            .border_1()
                            .border_color(theme.border)
                            .shadow_xs()
                    } else {
                        button
                            .text_color(theme.muted_foreground)
                            .hover(|button| button.text_color(theme.foreground))
                    }
                })
                .child(tab.label())
                .on_click(cx.listener(move |workspace, _, _, cx| workspace.open_tab(tab, cx))),
        );
    }

    let scan_control = match &workspace.scan.active {
        Some(active) => Button::new("clinical-cancel-scan")
            .outline()
            .icon(Icon::new(IconName::CircleStop))
            .label("Cancel scan")
            .disabled(active.cancelling)
            .on_click(cx.listener(|workspace, _, _, cx| workspace.cancel_scan(cx))),
        None => Button::new("clinical-choose-folder")
            .outline()
            .icon(Icon::new(IconName::FolderOpen))
            .label("Choose folder")
            .disabled(!workspace.can_start_scan())
            .on_click(cx.listener(|workspace, _, _, cx| workspace.choose_scan_folder(cx))),
    };
    let saved_root = workspace.results.saved_scan().map(|scan| scan.root.clone());
    let scan_again = rainbow_border(
        Button::new("clinical-scan-again")
            .ghost()
            .label("Scan")
            .disabled(saved_root.is_none() || !workspace.can_start_scan())
            .tooltip("Scan the open folder again")
            .on_click(cx.listener(move |workspace, _, _, cx| {
                if let Some(root) = saved_root.clone() {
                    workspace.scan_again(root, cx);
                }
            })),
        cx,
    );

    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_5()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.title_bar)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(img(crate::assets::CLINICAL_LOGO).size(px(24.)))
                .child(div().font_semibold().child("Clinical")),
        )
        .child(tabs)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(200.))
                .child(div().text_sm().font_medium().child(heading))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .line_clamp(1)
                        .child(description),
                ),
        )
        .child(scan_control)
        .child(scan_again)
        .child(
            Button::new("clinical-settings")
                .ghost()
                .icon(Icon::new(IconName::Settings))
                .tooltip("Settings")
                .on_click(cx.listener(|workspace, _, _, cx| {
                    workspace.settings_open = true;
                    cx.notify();
                })),
        )
        .child(
            Button::new("clinical-info")
                .ghost()
                .icon(Icon::new(IconName::Info))
                .tooltip(
                    "Scans only read. Nothing changes until you confirm.\n\
                     Moved items go to Trash; restore them from History.\n\
                     Duplicates are exact copies. Similar photos need your eye.",
                ),
        )
}

/// Wraps `inner` in a 1.5 px blue-to-pink ring, Clinical's accent for its main actions.
fn rainbow_border(inner: impl IntoElement, cx: &Context<Workspace>) -> Div {
    div()
        .p(px(1.5))
        .rounded(px(10.))
        .bg(linear_gradient(
            90.,
            linear_color_stop(rgb(0x6e8bff), 0.),
            linear_color_stop(rgb(0xff6fb5), 1.),
        ))
        .child(
            div()
                .rounded(px(8.5))
                .bg(cx.theme().background)
                .child(inner),
        )
}

impl Workspace {
    pub(super) fn open_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        for page in tab.pages() {
            self.load_page(*page, cx);
        }
    }

    /// Scan scope, exclusions, analysis, updates and theme, over either layout.
    pub(super) fn settings_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.settings_open {
            return None;
        }
        let theme = cx.theme();
        let row = |label: &'static str, control: AnyElement| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(div().font_medium().child(label))
                .child(control)
        };
        let content = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(overview::scope_card(self, cx))
            .child(overview::exclusions_card(self, cx))
            .child(overview::analysis_card(self, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(theme.border)
                    .child(row(
                        "Theme",
                        self.theme_buttons(false, cx).into_any_element(),
                    ))
                    .child(row(
                        concat!("Clinical v", env!("CARGO_PKG_VERSION")),
                        self.update.button(cx).into_any_element(),
                    )),
            )
            .child(
                div().flex().justify_end().child(
                    Button::new("settings-done")
                        .primary()
                        .label("Done")
                        .on_click(cx.listener(|workspace, _, _, cx| {
                            workspace.settings_open = false;
                            cx.notify();
                        })),
                ),
            );
        Some(trash::modal(
            "settings-dialog",
            IconName::Settings,
            "Settings",
            content,
            cx,
        ))
    }
}
