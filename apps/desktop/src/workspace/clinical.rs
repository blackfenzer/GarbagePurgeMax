//! Clinical's shell: the top bar (logo, three inspection tabs, search, folder, Scan,
//! Settings and "How it works"), the tab bodies, the Settings dialog and the toast.
//! Built from `ui` components to match `docs/design/clinical.html`.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use std::time::Duration;

use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, Context, Div, ExternalPaths, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, Window, deferred, div, ease_in_out, ease_out_quint, px, relative,
};
use scan_engine::{DEFAULT_IMAGE_WORKERS, DEFAULT_SCAN_THREADS};

use super::scan::format_bytes;
use super::ui::{self, Variant, color};
use super::{Page, Workspace, clean_tab, exclusions, history_tab, logo, preferences, space_tab};

/// One inspection job. Each tab gathers every page that job needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    /// Where space goes: disk, Space Map, files and details.
    #[default]
    Space,
    /// What can go: findings, their items and the cleanup queue.
    CleanUp,
    /// What happened: scans, moves and restores.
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
            Self::Space => &[Page::Overview, Page::SpaceMap, Page::Results],
            Self::CleanUp => &[Page::Review, Page::Cleanup],
            Self::History => &[Page::History, Page::Recovery],
        }
    }

    /// The tab that shows `page`.
    pub(super) fn of(page: Page) -> Self {
        Self::ALL
            .into_iter()
            .find(|tab| tab.pages().contains(&page))
            .unwrap_or_default()
    }
}

/// The image-worker choices in Settings; Auto is the engine's default.
const WORKER_CHOICES: [(&str, usize); 4] = [
    ("Auto", DEFAULT_IMAGE_WORKERS),
    ("2", 2),
    ("4", 4),
    ("8", 8),
];

const SCAN_THREAD_CHOICES: [(&str, usize); 4] =
    [("Auto", DEFAULT_SCAN_THREADS), ("1", 1), ("2", 2), ("8", 8)];

/// Thread-count choices, capped to the CPU's threads. "Auto" is `default` and stays lit
/// for it, so a numbered choice equal to it is not lit twice.
fn count_choices(
    id: &'static str,
    choices: [(&'static str, usize); 4],
    default: usize,
    current: usize,
    set: fn(&mut preferences::Preferences, usize),
    cx: &Context<Workspace>,
) -> Div {
    let max = preferences::max_workers();
    let default = default.min(max);
    let mut segments = ui::segments();
    for (index, (label, count)) in choices.into_iter().enumerate() {
        let count = count.min(max);
        let on = if index == 0 {
            current == default
        } else {
            current == count && count != default
        };
        segments = segments.child(ui::segment((id, index), label, on).py(px(4.)).on_click(
            cx.listener(move |workspace, _, _, cx| {
                workspace.change_preferences(cx, |preferences| set(preferences, count));
            }),
        ));
    }
    segments
}

/// The top bar's controls all share this height.
/// The command that registers Clinical's MCP server with Claude Code.
const CLAUDE_SETUP: &str = "claude mcp add clinical clinical-mcp";
const BAR_HEIGHT: f32 = 36.;
/// How long a tab takes to fade in.
const TAB_FADE: Duration = Duration::from_millis(220);

pub(super) fn render(workspace: &Workspace, window: &Window, cx: &Context<Workspace>) -> Div {
    let tab = workspace.tab;
    let viewport = window.viewport_size();
    let gutter = ui::page_gutter(f32::from(viewport.width));
    let has_scan = workspace.results.is_saved() || workspace.scan.report.is_some();
    let (top, dock) = bars(workspace, cx);
    let body = if workspace.scan.active.is_some() {
        loading_screen(workspace, cx)
    } else if !has_scan && tab != Tab::History {
        start_screen(workspace, cx)
    } else {
        match tab {
            Tab::Space => space_tab::render(
                workspace,
                gutter,
                (f32::from(viewport.width), f32::from(viewport.height)),
                cx,
            ),
            Tab::CleanUp => clean_tab::render(workspace, gutter, cx),
            Tab::History => history_tab::render(workspace, cx),
        }
    };
    // Each tab fades and rises in; the id changes with the tab so the animation reruns.
    // The headless smoke window never advances it, so its captures skip the fade.
    let body = div().relative().size_full().child(body);
    let body = if cfg!(feature = "ui-smoke") {
        body.into_any_element()
    } else {
        body.with_animation(
            ("tab-fade", tab as usize),
            Animation::new(TAB_FADE).with_easing(ease_out_quint()),
            |body, progress| body.opacity(progress).top(px((1. - progress) * 6.)),
        )
        .into_any_element()
    };
    // The page fills the window; the tab pill and the dock float over it, and pages keep
    // `ui::SAFE_TOP` and `ui::SAFE_BOTTOM` clear so nothing rests underneath them.
    div()
        .relative()
        .size_full()
        .bg(color(ui::CANVAS))
        .text_color(color(ui::INK))
        .text_size(px(14.))
        .child(body)
        .child(top)
        .child(dock)
}

const TAB_HEIGHT: f32 = 32.;
const TAB_GAP: f32 = 4.;

/// A tab's width: 16 px either side of its 14 px Monaspace label, plus the badge's
/// characters (11 px, 6 px padding a side) and a 6 px gap. Monaspace advances a little over
/// 0.6 em, so this allows 0.62 em and a few px to spare; the pill must never be narrower.
fn tab_width(label: &str, badge: Option<&str>) -> f32 {
    let text = label.chars().count() as f32 * 14. * 0.62;
    let badge = badge.map_or(0., |count| {
        6. + count.chars().count() as f32 * 11. * 0.62 + 12.
    });
    36. + text + badge
}

/// A count short enough for a badge: 999, then 1.2k, 35k, then 1.2M.
fn compact_count(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..10_000 => format!("{:.1}k", count as f64 / 1e3),
        10_000..1_000_000 => format!("{}k", (count as f64 / 1e3).round()),
        _ => format!("{:.1}M", count as f64 / 1e6),
    }
}

/// Dia's layout: a small centred pill with the logo and tabs on top (Settings and Info in
/// the corner), and a dock at the bottom holding search, the folder and Scan.
fn bars(workspace: &Workspace, cx: &Context<Workspace>) -> (AnyElement, AnyElement) {
    // Tabs are plain words. One warm pill sits behind the open tab and slides over from the
    // tab open before; Monaspace is fixed width, so each tab's width is known up front.
    let badge = workspace.results.saved_scan().and_then(|saved| {
        let groups = saved.duplicate_group_count + saved.similar_group_count;
        (groups > 0).then(|| compact_count(groups))
    });
    let widths = Tab::ALL.map(|tab| {
        tab_width(
            tab.label(),
            badge.as_deref().filter(|_| tab == Tab::CleanUp),
        )
    });
    let left_of =
        |tab: Tab| widths[..tab as usize].iter().sum::<f32>() + TAB_GAP * tab as usize as f32;
    let from = (
        left_of(workspace.previous_tab),
        widths[workspace.previous_tab as usize],
    );
    let to = (left_of(workspace.tab), widths[workspace.tab as usize]);
    let pill = div()
        .absolute()
        .top_0()
        .h(px(TAB_HEIGHT))
        .rounded(px(ui::PILL))
        .bg(color(ui::WARM_HOVER));
    let pill = if from == to || cfg!(feature = "ui-smoke") {
        pill.left(px(to.0)).w(px(to.1)).into_any_element()
    } else {
        pill.with_animation(
            (
                "tab-pill",
                workspace.previous_tab as usize * Tab::ALL.len() + workspace.tab as usize,
            ),
            Animation::new(ui::MOTION).with_easing(ease_out_quint()),
            move |pill, progress| {
                pill.left(px(from.0 + (to.0 - from.0) * progress))
                    .w(px(from.1 + (to.1 - from.1) * progress))
            },
        )
        .into_any_element()
    };
    let mut tabs = div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(TAB_GAP))
        .child(pill);
    for tab in Tab::ALL {
        let on = workspace.tab == tab;
        let segment = div()
            .id(("tab", tab as usize))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .w(px(widths[tab as usize]))
            .h(px(TAB_HEIGHT))
            .rounded(px(ui::PILL))
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .cursor_pointer()
            .map(|segment| {
                if on {
                    segment.text_color(color(ui::WARM_INK))
                } else {
                    segment.text_color(color(ui::MUTED)).hover(|segment| {
                        segment
                            .text_color(color(ui::WARM_INK))
                            .bg(color(ui::WARM_SUBTLE))
                    })
                }
            })
            .child(tab.label())
            .children(badge.clone().filter(|_| tab == Tab::CleanUp).map(ui::badge))
            .on_click(cx.listener(move |workspace, _, _, cx| workspace.open_tab(tab, cx)));
        tabs = tabs.child(segment);
    }

    let scanning = workspace.scan.active.is_some();
    let analysing = workspace.scan.analysis.is_some();
    let saved_root = workspace.results.saved_scan().map(|scan| scan.root.clone());
    let folder_name = saved_root
        .as_ref()
        .and_then(|root| root.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Choose folder".into());
    // The open folder reads as a quiet label that you can click to change.
    let folder = div()
        .id("choose-folder")
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(BAR_HEIGHT))
        .px(px(12.))
        .rounded(px(ui::PILL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(ui::TEXT))
        .child(Icon::new(IconName::FolderOpen).small())
        .child(
            div()
                .max_w(px(160.))
                .whitespace_nowrap()
                .text_ellipsis()
                .overflow_hidden()
                .child(folder_name),
        )
        .map(|folder| {
            if workspace.can_start_scan() {
                folder.cursor_pointer().hover(|folder| {
                    folder
                        .bg(color(ui::WARM_HOVER))
                        .text_color(color(ui::WARM_INK))
                })
            } else {
                folder.opacity(0.45)
            }
        });
    let folder = ui::with_tooltip(folder, "Choose a folder to scan")
        .on_click(cx.listener(|workspace, _, _, cx| workspace.choose_scan_folder(cx)));
    let scan_button = if let Some(active) = &workspace.scan.active {
        ui::button(
            "cancel-scan",
            if active.cancelling {
                "Cancelling…"
            } else {
                "Cancel scan"
            },
            Variant::Ghost,
            !active.cancelling,
            false,
        )
        .h(px(BAR_HEIGHT))
        .py_0()
        .px(px(16.))
        .rounded(px(BAR_HEIGHT / 2.))
        .on_click(cx.listener(|workspace, _, _, cx| workspace.cancel_scan(cx)))
    } else {
        let enabled = saved_root.is_some() && workspace.can_start_scan();
        // A solid warm-black pill, like Dia's main button: a thin gradient ring on a pill
        // this short always looked heavier at its ends.
        let button = ui::button("scan", "", Variant::Primary, enabled, false)
            .bg(color(ui::WARM_INK))
            .h(px(BAR_HEIGHT))
            .py_0()
            .px(px(18.))
            .rounded(px(BAR_HEIGHT / 2.))
            .child(Icon::new(IconName::Glasses).small())
            .child("Scan");
        let button = ui::with_tooltip(button, "Scan the open folder again");
        if enabled {
            button.on_click(cx.listener(move |workspace, _, _, cx| {
                if let Some(root) = saved_root.clone() {
                    workspace.scan_again(root, cx);
                }
            }))
        } else {
            button
        }
    };

    let corner_button = |id: &'static str, icon: IconName| {
        ui::row_icon_button(id, icon)
            .size(px(BAR_HEIGHT))
            .rounded(px(ui::PILL))
    };
    let mut bar = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .px(px(24.))
        .pt(px(14.))
        .pb(px(14.))
        .bg(ui::canvas_fade(180.))
        .child(
            div()
                .occlude()
                .flex()
                .items_center()
                .gap(px(2.))
                .p(px(4.))
                .rounded(px(ui::PILL))
                .bg(color(ui::WHITE))
                .shadow(ui::soft_shadow())
                .child(div().flex().px(px(10.)).child(logo::logo(
                    "bar-logo",
                    22.,
                    scanning || analysing,
                )))
                .child(tabs),
        )
        .child(
            div()
                .absolute()
                .top(px(16.))
                .right(px(20.))
                .flex()
                .gap(px(2.))
                .child(
                    ui::with_tooltip(corner_button("settings", IconName::Settings), "Settings")
                        .on_click(cx.listener(|workspace, _, _, cx| {
                            workspace.settings_open = true;
                            workspace.info_open = false;
                            cx.notify();
                        })),
                )
                .child(
                    ui::with_tooltip(
                        corner_button("how-it-works", IconName::Info),
                        "How Clinical works",
                    )
                    .on_click(cx.listener(|workspace, _, _, cx| {
                        workspace.info_open = !workspace.info_open;
                        cx.notify();
                    })),
                ),
        );
    // The dock: one white pill, search first, then where you are and the one action.
    let dock = div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .flex()
        .flex_col()
        .items_center()
        .px(px(24.))
        .pt(px(16.))
        .pb(px(18.))
        .bg(ui::canvas_fade(0.))
        .child(
            div()
                .occlude()
                .flex()
                .items_center()
                .gap(px(6.))
                .w_full()
                .max_w(px(680.))
                .p(px(5.))
                .rounded(px(ui::PILL))
                .bg(color(ui::WHITE))
                .shadow(ui::soft_shadow())
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        ui::search_box(workspace.search_input())
                            .h(px(BAR_HEIGHT))
                            .py_0(),
                    ),
                )
                .child(
                    div()
                        .flex_none()
                        .w(px(1.))
                        .h(px(20.))
                        .bg(color(ui::WARM_LINE)),
                )
                .child(folder)
                .child(scan_button),
        )
        .into_any_element();
    if scanning || analysing {
        // A thin rainbow along the window's top edge while a scan or analysis runs.
        bar = bar.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top_0()
                .h(px(2.))
                .child(ui::rainbow_fill(0.)),
        );
    }
    if workspace.info_open {
        // Painted after the page, so the page never covers it.
        bar = bar.child(deferred(ui::pop_in("info-popover", info_popover(cx))).with_priority(1));
    }
    (bar.into_any_element(), dock)
}

fn info_popover(cx: &Context<Workspace>) -> Div {
    div()
        .absolute()
        .right(px(20.))
        .top(px(58.))
        .w(px(300.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .p_4()
        .rounded(px(ui::CARD_RADIUS))
        .border_1()
        .border_color(color(ui::BORDER))
        .bg(color(ui::WHITE))
        .shadow_lg()
        .text_sm()
        .text_color(color(ui::TEXT))
        .occlude()
        .child(ui::heading("How it works"))
        .child("Scans only read. Nothing changes until you confirm.")
        .child("Moved items go to Trash. Restore them from History.")
        .child("Duplicates are exact copies. Similar photos need your eye.")
        .child(div().flex().justify_end().child(
            ui::button("info-done", "Got it", Variant::Ghost, true, true).on_click(cx.listener(
                |workspace, _, _, cx| {
                    workspace.info_open = false;
                    cx.notify();
                },
            )),
        ))
}

impl Workspace {
    pub(super) fn open_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.previous_tab = self.tab;
        self.tab = tab;
        self.info_open = false;
        for page in tab.pages() {
            self.load_page(*page, cx);
        }
    }

    /// Scan scope, exclusions, duplicate analysis and updates.
    pub(super) fn settings_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.settings_open {
            return None;
        }
        let preferences = self.preferences;
        let can_change_scope = self.can_start_scan();
        let exclusions_locked = self.exclusion_controls_disabled();
        let section = |label: &'static str| {
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(ui::MUTED))
                .child(label)
        };
        let row = |label: &'static str, hint: Option<(&'static str, &'static str)>| {
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(px(6.))
                .font_weight(FontWeight::MEDIUM)
                .child(label)
                .children(hint.map(|(id, text)| ui::info_hint(id, text)))
        };

        let smart_scope = ui::switch("smart-scope", preferences.smart_scope);
        let smart_scope = if can_change_scope {
            smart_scope.on_click(cx.listener(|workspace, _, _, cx| {
                workspace.change_preferences(cx, |preferences| {
                    preferences.smart_scope = !preferences.smart_scope;
                });
            }))
        } else {
            smart_scope.opacity(0.45)
        };

        let add = |id: &'static str, label: &'static str, folder: bool| {
            let button = ui::button(id, label, Variant::Ghost, !exclusions_locked, true);
            if exclusions_locked {
                button
            } else {
                button.on_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.choose_exclusion(folder, cx);
                }))
            }
        };
        let mut excluded = div()
            .flex()
            .flex_col()
            .rounded(px(12.))
            .border_1()
            .border_color(color(ui::BORDER));
        if self.exclusions.paths.is_empty() {
            excluded = excluded.child(
                div()
                    .p_3()
                    .text_sm()
                    .text_center()
                    .text_color(color(ui::MUTED))
                    .child("Nothing excluded"),
            );
        }
        for (index, path) in self.exclusions.paths.iter().enumerate() {
            let remove = path.clone();
            let label = exclusions::path_label(path);
            let remove_button = ui::row_icon_button(("remove-exclusion", index), IconName::Close);
            let remove_button = if exclusions_locked {
                remove_button.opacity(0.45)
            } else {
                ui::with_tooltip(remove_button, "Remove").on_click(cx.listener(
                    move |workspace, _, _, cx| workspace.remove_exclusion(remove.clone(), cx),
                ))
            };
            excluded = excluded.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_3()
                    .pr_2()
                    .py(px(6.))
                    .when(index > 0, |row| {
                        row.border_t_1().border_color(color(ui::ROW_LINE))
                    })
                    .text_sm()
                    .child(div().flex_1().min_w(px(0.)).text_ellipsis().child(label))
                    .child(remove_button),
            );
        }
        let exclusions_error = self.exclusions.error.clone();

        let auto_analyze = ui::switch("auto-analyze", preferences.auto_analyze).on_click(
            cx.listener(|workspace, _, _, cx| {
                workspace.change_preferences(cx, |preferences| {
                    preferences.auto_analyze = !preferences.auto_analyze;
                });
            }),
        );
        let workers = count_choices(
            "workers",
            WORKER_CHOICES,
            DEFAULT_IMAGE_WORKERS,
            preferences.analysis_workers,
            |preferences, count| preferences.analysis_workers = count,
            cx,
        );
        let scan_threads = count_choices(
            "scan-threads",
            SCAN_THREAD_CHOICES,
            DEFAULT_SCAN_THREADS,
            preferences.scan_threads,
            |preferences, count| preferences.scan_threads = count,
            cx,
        );
        let analysis_button = if self.scan.analysis.is_some() {
            ui::button(
                "cancel-analysis",
                "Stop analysis",
                Variant::Ghost,
                true,
                true,
            )
            .on_click(cx.listener(|workspace, _, _, cx| workspace.cancel_analysis(cx)))
        } else {
            let saved = self.results.saved_scan().cloned();
            let enabled = saved.is_some() && self.can_start_scan();
            let button = ui::button(
                "run-analysis",
                "Run analysis now",
                Variant::Ghost,
                enabled,
                true,
            );
            if enabled {
                button.on_click(cx.listener(move |workspace, _, _, cx| {
                    if let Some(scan) = saved.clone() {
                        workspace.start_analysis(scan, cx);
                    }
                }))
            } else {
                button
            }
        };

        // Claude (MCP): off until the user turns it on.
        let claude_switch = ui::switch("claude-remote", preferences.claude_remote).on_click(
            cx.listener(|workspace, _, window, cx| {
                workspace.change_preferences(cx, |preferences| {
                    preferences.claude_remote = !preferences.claude_remote;
                });
                workspace.sync_claude_remote(window, cx);
            }),
        );
        let (claude_status, claude_dot) = match (&self.claude_remote, &self.claude_remote_error) {
            (_, Some(error)) => (
                format!("Could not open the connection: {error}"),
                ui::Tone::Danger,
            ),
            (Some(_), None) => (
                "On · Claude on this computer can connect".to_string(),
                ui::Tone::Safe,
            ),
            (None, None) => ("Off · nothing is listening".to_string(), ui::Tone::Neutral),
        };
        let setup = CLAUDE_SETUP;
        let claude_setup = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(8.))
                    .bg(color(ui::SUBTLE))
                    .border_1()
                    .border_color(color(ui::BORDER))
                    .font_family(ui::PATH_FONT)
                    .text_xs()
                    .text_color(color(ui::TEXT))
                    .truncate()
                    .child(setup),
            )
            .child(
                ui::with_tooltip(
                    ui::icon_button("claude-copy", IconName::Copy),
                    "Copy the command that adds Clinical to Claude Code",
                )
                .on_click(cx.listener(move |workspace, _, _, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(setup.into()));
                    workspace.show_toast("Copied. Run it in a terminal.".into(), None, cx);
                })),
            );

        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(section("Scan"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(row(
                        "Smart scope",
                        Some((
                            "smart-scope-hint",
                            "Skips dependency and build folders inside projects, and never reads \
                         app bundles, system folders or cloud-only files for duplicates.",
                        )),
                    ))
                    .child(smart_scope),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(row(
                                "Exclusions",
                                Some(("exclusions-hint", "Skipped in every future scan.")),
                            ))
                            .child(add("exclude-folder", "+ Folder", true))
                            .child(add("exclude-file", "+ File", false)),
                    )
                    .child(excluded)
                    .children(
                        exclusions_error
                            .map(|error| div().text_xs().text_color(color(0xb42318)).child(error)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(row(
                        "Scan threads",
                        Some((
                            "scan-threads-hint",
                            "Folders listed at once while scanning. More is faster on SSDs; on a \
                             hard disk, 1 or 2 avoids seeking back and forth.",
                        )),
                    ))
                    .child(scan_threads),
            )
            .child(ui::divider())
            .child(section("Duplicate analysis"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(row("Analyze after each scan", None))
                    .child(auto_analyze),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(row(
                        "Image workers",
                        Some((
                            "workers-hint",
                            "More workers compare similar photos faster but use more CPU.",
                        )),
                    ))
                    .child(workers),
            )
            .child(analysis_button)
            .child(ui::divider())
            .child(section("Claude (MCP)"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(row(
                        "Let Claude connect",
                        Some((
                            "claude-hint",
                            "Lets Claude Code read your scans and show, queue or, after you say yes \
                             in chat, move files through the clinical-mcp server. Only programs on \
                             this computer with this session's secret key can connect.",
                        )),
                    ))
                    .child(claude_switch),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(ui::dot(claude_dot))
                    .child(ui::caption(claude_status)),
            )
            .child(claude_setup)
            .child(ui::caption(
                "Install the server once with cargo install --locked --path apps/clinical-mcp.",
            ))
            .child(ui::divider())
            .child(section("About"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .gap(px(6.))
                            .child(
                                div()
                                    .font_family(ui::HEADING_FONT)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("Clinical"),
                            )
                            .child(
                                div()
                                    .text_color(color(ui::MUTED))
                                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(self.update.view(cx)),
            );
        let close = |workspace: &mut Workspace, cx: &mut Context<Workspace>| {
            workspace.settings_open = false;
            cx.notify();
        };
        let footer = ui::button("settings-done", "Done", Variant::Primary, true, true)
            .px(px(18.))
            .on_click(cx.listener(move |workspace, _, _, cx| close(workspace, cx)))
            .into_any_element();
        Some(ui::modal(
            "settings",
            "Settings",
            520.,
            body,
            Some(footer),
            ui::close_button("settings-close")
                .on_click(cx.listener(move |workspace, _, _, cx| close(workspace, cx))),
        ))
    }

    /// The toast card at the bottom of the window.
    pub(super) fn toast_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let serial = toast.serial;
        let close = move |workspace: &mut Self, cx: &mut Context<Self>| {
            workspace.hide_toast(serial, cx);
        };
        let action = toast.action;
        let card = div()
            .id("toast")
            .flex()
            .items_center()
            .gap_3()
            .pl_4()
            .pr_2()
            .py_2()
            .relative()
            .overflow_hidden()
            .rounded(px(ui::SOFT_RADIUS))
            .bg(color(ui::WHITE))
            .text_sm()
            .shadow(ui::soft_shadow())
            .child(toast.message.clone())
            // A thin bar runs down while the toast waits to hide itself. It spans only the
            // straight part of the bottom edge: GPUI clips to the card's rectangle, not its
            // rounded corners, so a full-width bar would poke past the curves.
            .child(
                div()
                    .absolute()
                    .left(px(ui::SOFT_RADIUS))
                    .right(px(ui::SOFT_RADIUS))
                    .bottom_0()
                    .h(px(2.))
                    .child(
                        div()
                            .h_full()
                            .w_full()
                            .child(ui::rainbow_fill(1.))
                            .with_animation(
                                "toast-time",
                                Animation::new(Duration::from_secs(super::TOAST_SECONDS)),
                                |bar, progress| bar.w(relative(1. - progress)),
                            ),
                    ),
            )
            .children(toast.action.map(|(label, page)| {
                ui::button("toast-action", label, Variant::Primary, true, true)
                    .bg(color(ui::WARM_INK))
                    .rounded(px(ui::PILL))
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        cx.stop_propagation();
                        workspace.show_page(page);
                        workspace.load_page(page, cx);
                        close(workspace, cx);
                    }))
            }))
            .child(
                ui::button("toast-dismiss", "Dismiss", Variant::Quiet, true, true).on_click(
                    cx.listener(move |workspace, _, _, cx| {
                        cx.stop_propagation();
                        close(workspace, cx);
                    }),
                ),
            )
            // Clicking anywhere on a toast with a page opens that page.
            .when_some(action, |card, (_, page)| {
                card.cursor_pointer()
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.show_page(page);
                        workspace.load_page(page, cx);
                        close(workspace, cx);
                    }))
            });
        // It rises in above the dock and sinks back down when it goes.
        let card = if toast.leaving {
            ui::leave(("toast-out", serial), 24., card)
        } else {
            ui::enter(("toast-in", serial), 24., card)
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(ui::SAFE_BOTTOM))
                .flex()
                .justify_center()
                .child(card)
                .into_any_element(),
        )
    }
}

/// Shown instead of a tab while a scan indexes: the turning hourglass, live counts and a
/// running bar.
fn loading_screen(workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let Some(active) = &workspace.scan.active else {
        return div().into_any_element();
    };
    let name = active.root.file_name().map_or_else(
        || active.root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let progress = active.progress;
    let heading = if active.analyzing {
        format!("Checking {name} for duplicates")
    } else {
        format!("Scanning {name}")
    };
    let bar = div()
        .relative()
        .w(px(280.))
        .h(px(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(color(ui::TRACK))
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(px(110.))
                .child(ui::rainbow_fill(2.))
                .with_animation(
                    "scan-bar",
                    Animation::new(Duration::from_millis(1300))
                        .repeat()
                        .with_easing(ease_in_out),
                    |bar, progress| bar.left(px(-110. + progress * 390.)),
                ),
        );
    let cancel = ui::button(
        "loading-cancel",
        if active.cancelling {
            "Cancelling…"
        } else {
            "Cancel"
        },
        Variant::Quiet,
        !active.cancelling,
        true,
    );
    let cancel = if active.cancelling {
        cancel
    } else {
        cancel.on_click(cx.listener(|workspace, _, _, cx| workspace.cancel_scan(cx)))
    };
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.))
                .child(logo::logo("loading-logo", 72., true))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(heading),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(color(ui::MUTED))
                        .child(format!(
                            "{} files · {}",
                            progress.files,
                            format_bytes(progress.logical_bytes)
                        )),
                )
                .child(bar)
                .child(cancel),
        )
        .into_any_element()
}

/// Shown before any scan: a dashed drop area that also opens the folder picker.
fn start_screen(workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let enabled = workspace.can_start_scan();
    let mut zone = div()
        .id("start-drop")
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .w(px(520.))
        .max_w(relative(1.))
        .h(px(280.))
        .rounded(px(18.))
        .border_2()
        .border_dashed()
        .border_color(color(ui::CONTROL_BORDER))
        .bg(color(ui::SUBTLE))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(56.))
                .rounded_full()
                .border_1()
                .border_color(color(ui::BORDER))
                .bg(color(ui::WHITE))
                .text_color(color(ui::RAINBOW[1]))
                .child(Icon::new(IconName::FolderOpen).large()),
        )
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Choose or drop a folder to start"),
        )
        .child(ui::caption(
            "Clinical only reads it. Nothing moves until you confirm.",
        ))
        .child(ui::rainbow_ring(
            ui::CONTROL_RADIUS,
            ui::rainbow_button("start-choose", "Choose folder", enabled, true),
        ));
    if enabled {
        zone = zone
            .cursor_pointer()
            .hover(|style| {
                style
                    .border_color(color(ui::RAINBOW[1]))
                    .bg(color(ui::SELECTED))
            })
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style
                    .border_color(color(ui::RAINBOW[1]))
                    .bg(color(ui::SELECTED))
            })
            .on_drop(cx.listener(|workspace, paths: &ExternalPaths, _, cx| {
                // Only a folder can be scanned; a dropped file is ignored.
                if let Some(folder) = paths.paths().iter().find(|path| path.is_dir()) {
                    workspace.scan_again(folder.clone(), cx);
                }
            }))
            .on_click(cx.listener(|workspace, _, _, cx| workspace.choose_scan_folder(cx)));
    }
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.))
        .child(zone)
        .into_any_element()
}

#[cfg(test)]
mod badge_tests {
    use super::compact_count;

    #[test]
    fn big_counts_stay_short() {
        assert_eq!(compact_count(42), "42");
        assert_eq!(compact_count(1_234), "1.2k");
        assert_eq!(compact_count(34_968), "35k");
        assert_eq!(compact_count(2_500_000), "2.5M");
    }
}
