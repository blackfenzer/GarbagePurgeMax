//! The Clean up tab's findings nav and the selected finding's list, drawn from `Review`'s
//! state. Queueing goes through `Workspace::queue_cleanup`, which checks every item again.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ObjectFit, ParentElement as _, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    div, img, px,
};
use scan_engine::{CleanupKind, RiskTier, SIMILAR_IMAGE_DISTANCE, assess_risk};
use scan_store::SavedScan;

use super::{Evidence, MAX_CARDS, Member, PAGE_SIZE, Review, ReviewKind, Tally, hex, status};
use crate::workspace::Workspace;
use crate::workspace::cleanup::Cleanup;
use crate::workspace::scan::{count, format_bytes};
use crate::workspace::ui::{self, Tone, Variant, color};

/// One row of the findings nav.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Finding {
    Kind(ReviewKind),
    /// A cleanup-candidate rule, by `CleanupKind::ALL` position.
    Rule(usize),
}

impl Finding {
    fn label(self) -> &'static str {
        match self {
            Self::Kind(ReviewKind::ExactDuplicates) => "Exact duplicates",
            Self::Kind(ReviewKind::SimilarImages) => "Similar images",
            Self::Kind(ReviewKind::CleanupCandidates) => "Cleanup candidates",
            Self::Kind(ReviewKind::EmptyFolders) => "Empty folders",
            Self::Rule(rule) => CleanupKind::ALL[rule].label(),
        }
    }

    fn tone(self) -> (Tone, &'static str) {
        match self {
            Self::Kind(ReviewKind::ExactDuplicates | ReviewKind::EmptyFolders) => {
                (Tone::Safe, "Safe")
            }
            Self::Rule(rule) => match CleanupKind::ALL[rule] {
                CleanupKind::EmptyFile => (Tone::Safe, "Safe"),
                CleanupKind::TemporaryFile | CleanupKind::AppCache => (Tone::Rebuilds, "Rebuilds"),
                _ => (Tone::Check, "Check"),
            },
            Self::Kind(_) => (Tone::Check, "Check"),
        }
    }

    fn why(self) -> String {
        match self {
            Self::Kind(ReviewKind::ExactDuplicates) => "Byte-for-byte identical, verified with SHA-256 and a full comparison. Pick the copy to keep; the others can then be queued.".into(),
            Self::Kind(ReviewKind::SimilarImages) => format!("Images whose difference hash is within {SIMILAR_IMAGE_DISTANCE} of 64 bits. They look alike but are not verified copies, so they cannot be queued here."),
            Self::Kind(ReviewKind::EmptyFolders) => "Folders with nothing inside, hidden entries included. Emptiness is checked again before anything moves.".into(),
            Self::Kind(ReviewKind::CleanupCandidates) => "Matched by name, size, location or age only.".into(),
            Self::Rule(rule) => format!(
                "{} matched by name, size, location or age only. Review each file; protected items stay blocked.",
                CleanupKind::ALL[rule].label()
            ),
        }
    }
}

/// What a checkbox does when clicked.
enum Toggle {
    Queue(Vec<(PathBuf, Option<PathBuf>)>),
    Unqueue(Vec<i64>),
    /// Open a group, keep its default copy and queue the others.
    QueueGroup(u64),
    /// Queue similar images you picked; they are not verified copies.
    QueuePicked(Vec<PathBuf>),
}

impl Review {
    fn finding(&self) -> Finding {
        match (self.kind, self.selected_group) {
            (ReviewKind::CleanupCandidates, Some(group_id)) => Finding::Rule(group_id as usize - 1),
            (kind, _) => Finding::Kind(kind),
        }
    }

    /// The left column: what the findings could free and one row per finding.
    pub(in crate::workspace) fn render_nav(&self, cx: &Context<Workspace>) -> Div {
        let findings = self
            .findings
            .as_ref()
            .filter(|findings| Some(findings.scan_id) == self.scan.as_ref().map(|scan| scan.id));
        let can_go = findings.map(|findings| {
            findings
                .rules
                .iter()
                .fold(findings.exact.bytes, |sum, rule| sum + rule.bytes)
        });
        let mut rows: Vec<(Finding, String)> = Vec::new();
        let figure = |tally: Option<Tally>, noun: &str| match tally {
            Some(tally) if tally.bytes > 0 => format_bytes(tally.bytes),
            Some(tally) => count(tally.items, noun),
            None => "…".into(),
        };
        rows.push((
            Finding::Kind(ReviewKind::ExactDuplicates),
            figure(findings.map(|findings| findings.exact), "group"),
        ));
        rows.push((
            Finding::Kind(ReviewKind::SimilarImages),
            findings.map_or_else(
                || "…".into(),
                |findings| count(findings.similar.items, "group"),
            ),
        ));
        match findings {
            Some(findings) => rows.extend(
                findings
                    .rules
                    .iter()
                    .enumerate()
                    .filter(|(_, tally)| tally.items > 0)
                    .map(|(rule, tally)| (Finding::Rule(rule), figure(Some(*tally), "file"))),
            ),
            None => rows.push((Finding::Kind(ReviewKind::CleanupCandidates), "…".into())),
        }
        rows.push((
            Finding::Kind(ReviewKind::EmptyFolders),
            findings.map_or_else(|| "…".into(), |findings| findings.empty_folders.to_string()),
        ));

        let selected = self.finding();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .gap(px(2.))
            .child(
                div()
                    .px(px(14.))
                    .pb(px(16.))
                    .child(ui::caption("Can go"))
                    .child(
                        div()
                            .font_family(ui::HEADING_FONT)
                            .text_size(px(34.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(ui::WARM_INK))
                            .child(can_go.map_or_else(|| "—".into(), format_bytes)),
                    ),
            )
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, (finding, figure))| {
                        let on = finding == selected
                            || (matches!(finding, Finding::Kind(ReviewKind::CleanupCandidates))
                                && matches!(selected, Finding::Rule(_)));
                        div()
                            .id(("finding", index))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(14.))
                            .py(px(10.))
                            .rounded(px(ui::PILL))
                            .cursor_pointer()
                            .map(|row| {
                                if on {
                                    row.bg(color(ui::WHITE)).shadow(ui::soft_shadow())
                                } else {
                                    row.text_color(color(ui::TEXT))
                                        .hover(|row| row.bg(color(ui::WARM_HOVER)))
                                }
                            })
                            .on_click(cx.listener(move |workspace, _, _, cx| match finding {
                                Finding::Kind(kind) => workspace.review.show(kind, cx),
                                Finding::Rule(rule) => workspace.review.show_rule(rule, cx),
                            }))
                            .child(ui::dot(finding.tone().0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(finding.label()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(color(ui::MUTED))
                                    .child(figure),
                            )
                    }),
            )
    }

    /// The middle column: the selected finding's title, risk and items.
    pub(in crate::workspace) fn render_list(
        &self,
        queue: &Cleanup,
        locked: bool,
        cx: &Context<Workspace>,
    ) -> Div {
        let finding = self.finding();
        let page = div().flex().flex_col().flex_1().min_w(px(0.)).gap(px(12.));
        let Some(scan) = &self.scan else {
            return page.child(empty_card("Scan a folder in Space to see what can go."));
        };
        let locked = locked || queue.busy || self.loading;
        let (tone, risk) = finding.tone();
        let rows = self.rows(scan, queue, locked, cx);
        let queue_all = rows.queue_all.map(|items| {
            let scan = scan.clone();
            let enabled = !locked && !items.is_empty();
            let button = ui::button("queue-all", "Queue all", Variant::Ghost, enabled, true)
                .rounded(px(ui::PILL));
            if enabled {
                button.on_click(cx.listener(move |workspace, _, _, cx| {
                    workspace.queue_cleanup(scan.clone(), items.clone(), cx)
                }))
            } else {
                button
            }
        });
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .child(ui::title(finding.label()))
            .child(ui::tone_chip(risk, tone))
            .child(ui::info_hint("finding-why", finding.why()))
            .child(div().flex_1())
            .children(queue_all);

        let how_to = ui::caption(match self.kind {
            ReviewKind::ExactDuplicates => {
                "Keep marks the copy that stays. Tick a group to queue the other copies."
            }
            ReviewKind::SimilarImages => {
                "Look alike, not identical. Keep the best one, then tick the group or single images."
            }
            _ => "Tick what can go. Nothing moves until you confirm in the queue.",
        });
        let message = if self.loading && rows.items.is_empty() {
            Some("Loading…".to_string())
        } else if let Some(error) = &self.error {
            Some(error.clone())
        } else if rows.items.is_empty() && self.searching() {
            Some("Nothing here matches the search".to_string())
        } else if rows.items.is_empty() {
            Some(status::empty_message(self.kind, scan).into())
        } else {
            None
        };
        let mut card = ui::soft_card().flex().flex_col().p(px(6.));
        let last = rows.items.len().saturating_sub(1);
        for (index, row) in rows.items.into_iter().enumerate() {
            card = card.child(row.when(index < last || rows.footer.is_some(), |row| {
                row.border_b_1().border_color(color(ui::WARM_LINE))
            }));
        }
        if let Some(message) = message {
            card = card.child(
                div()
                    .px(px(14.))
                    .py(px(24.))
                    .text_size(px(13.))
                    .text_color(color(ui::MUTED))
                    .text_center()
                    .child(message),
            );
        }
        page.gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .px(px(4.))
                    .child(header)
                    .child(how_to)
                    .children(status::notice(self.kind, scan).map(ui::caption)),
            )
            // Switching finding eases the new list in.
            .child(ui::enter(
                ("finding-list", finding_key(finding)),
                10.,
                card.children(rows.footer),
            ))
    }

    fn rows(
        &self,
        scan: &SavedScan,
        queue: &Cleanup,
        locked: bool,
        cx: &Context<Workspace>,
    ) -> Rows {
        match self.kind {
            ReviewKind::ExactDuplicates | ReviewKind::SimilarImages => Rows {
                items: self
                    .groups
                    .iter()
                    .map(|group| self.group_row(group, scan, queue, locked, cx))
                    .collect(),
                queue_all: None,
                footer: self.pager(cx),
            },
            ReviewKind::CleanupCandidates => {
                let Some(group) = self
                    .groups
                    .iter()
                    .find(|group| Some(group.group_id) == self.selected_group)
                else {
                    return Rows::default();
                };
                let members = self
                    .candidate_groups
                    .get(group.group_id as usize - 1)
                    .map_or(&[][..], Vec::as_slice);
                let items = members
                    .iter()
                    .enumerate()
                    .map(|(index, member)| {
                        let file = &member.file;
                        let detail = match &member.evidence {
                            Some(Evidence::Cleanup(candidate)) => candidate.evidence.clone(),
                            _ => parent(&file.path),
                        };
                        self.path_row(
                            "candidate",
                            index,
                            &file.path,
                            file.read_only,
                            detail,
                            format_bytes(file.logical_bytes),
                            scan,
                            queue,
                            locked,
                            cx,
                        )
                    })
                    .collect();
                let hidden = group.file_count.saturating_sub(MAX_CARDS as u64);
                Rows {
                    items,
                    queue_all: Some(queueable(
                        members
                            .iter()
                            .map(|member| (&member.file.path, member.file.read_only)),
                        queue,
                    )),
                    footer: (hidden > 0).then(|| {
                        footer(format!(
                            "Showing the largest {MAX_CARDS} of {} files",
                            group.file_count
                        ))
                    }),
                }
            }
            ReviewKind::EmptyFolders => Rows {
                items: self
                    .empty_folders
                    .iter()
                    .enumerate()
                    .map(|(index, folder)| {
                        self.path_row(
                            "empty-folder",
                            index,
                            &folder.path,
                            false,
                            parent(&folder.path),
                            "Empty".into(),
                            scan,
                            queue,
                            locked,
                            cx,
                        )
                    })
                    .collect(),
                queue_all: Some(queueable(
                    self.empty_folders
                        .iter()
                        .map(|folder| (&folder.path, false)),
                    queue,
                )),
                footer: self.pager(cx),
            },
        }
    }

    /// A candidate file or empty folder: checkbox, name, detail, risk and size.
    #[allow(clippy::too_many_arguments)]
    fn path_row(
        &self,
        prefix: &'static str,
        index: usize,
        path: &Path,
        read_only: bool,
        detail: String,
        size: String,
        scan: &SavedScan,
        queue: &Cleanup,
        locked: bool,
        cx: &Context<Workspace>,
    ) -> Div {
        let risk = assess_risk(path, read_only);
        let queued = queue.queued_id(path);
        let blocked = if locked {
            Some(LOCKED)
        } else if risk.tier == RiskTier::Protected && queued.is_none() {
            Some("Protected: cleanup is blocked for this item")
        } else {
            None
        };
        let toggle = match queued {
            Some(id) => Toggle::Unqueue(vec![id]),
            None => Toggle::Queue(vec![(path.to_path_buf(), None)]),
        };
        let id = |part: &str| ElementId::Name(format!("{prefix}-{part}-{index}").into());
        let hint = if queued.is_some() {
            "Take it out of the queue"
        } else {
            "Add it to the queue"
        };
        item_row(
            checkbox(
                id("check"),
                queued.is_some(),
                blocked,
                hint,
                toggle,
                scan,
                cx,
            ),
            ui::with_tooltip(
                div()
                    .id(id("name"))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w(px(0.))
                    .child(name_line(file_name(path)))
                    .children(
                        queue
                            .notes
                            .get(path)
                            .map(|reason| ui::claude_chip(id("claude"), reason)),
                    ),
                path.display().to_string(),
            )
            .into_any_element(),
            detail,
            risk_chip(id("risk"), risk.tier, risk.reason),
            size,
        )
    }

    /// An exact-duplicate or similar-image group, with its members when expanded.
    fn group_row(
        &self,
        group: &scan_store::ReviewGroup,
        scan: &SavedScan,
        queue: &Cleanup,
        locked: bool,
        cx: &Context<Workspace>,
    ) -> Div {
        let group_id = group.group_id;
        let open = self.selected_group == Some(group_id);
        let exact = self.kind == ReviewKind::ExactDuplicates;
        let each = group.logical_bytes / group.file_count.max(1);
        let members: &[Member] = if open { &self.members } else { &[] };
        let name = members
            .first()
            .map(|member| file_name(&member.file.path))
            .unwrap_or_else(|| format!("Group {group_id}"));
        let (detail, size) = if exact {
            (
                format!(
                    "{} identical copies of {}",
                    group.file_count,
                    format_bytes(each)
                ),
                format_bytes(group.logical_bytes.saturating_sub(each)),
            )
        } else {
            (
                format!(
                    "{} similar images · compare before moving",
                    group.file_count
                ),
                format_bytes(group.logical_bytes),
            )
        };

        // Copies other than the kept one, queued or not; protected copies are left alone.
        let others: Vec<&Member> = members
            .iter()
            .filter(|member| Some(&member.file.path) != self.keeper.as_ref())
            .filter(|member| {
                assess_risk(&member.file.path, member.file.read_only).tier != RiskTier::Protected
            })
            .collect();
        let queued: Vec<i64> = others
            .iter()
            .filter_map(|member| queue.queued_id(&member.file.path))
            .collect();
        let on = self.keeper.is_some() && !others.is_empty() && queued.len() == others.len();
        let blocked = if locked {
            Some(LOCKED)
        } else if open && !self.loading && self.keeper.is_some() && others.is_empty() {
            Some("Every other copy is protected")
        } else {
            None
        };
        // Ticking a closed group opens it, keeps its oldest copy and queues the others.
        let toggle = if on {
            Toggle::Unqueue(queued)
        } else if open && !self.loading && self.keeper.is_some() {
            self.queue_others_toggle(queue)
        } else {
            Toggle::QueueGroup(group_id)
        };
        let hint = if on {
            "Take the other copies out of the queue"
        } else if exact {
            "Queue every copy except the one marked Keeping"
        } else {
            "Queue every image except the one marked Keeping. They look alike but are not identical"
        };
        let chevron = ui::with_tooltip(
            ui::row_icon_button(
                ("group-chevron", group_id),
                if open {
                    IconName::ChevronUp
                } else {
                    IconName::ChevronDown
                },
            ),
            if open { "Hide files" } else { "Show files" },
        )
        .on_click(cx.listener(move |workspace, _, _, cx| {
            if open {
                workspace.review.collapse(cx);
            } else {
                workspace.review.select_group(group_id, cx);
            }
        }));
        let row = item_row(
            checkbox(
                ("group-check", group_id),
                on,
                blocked,
                hint,
                toggle,
                scan,
                cx,
            ),
            name_line(name).into_any_element(),
            detail,
            None,
            size,
        )
        .child(chevron);
        if !open {
            return row;
        }
        let copies =
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .pl(px(46.))
                .pr(px(14.))
                .pb(px(12.))
                .children(members.iter().enumerate().map(|(index, member)| {
                    self.member_row(index, member, exact, queue, locked, cx)
                }))
                .when(members.is_empty(), |copies| {
                    copies.child(ui::caption(if self.loading {
                        "Loading…"
                    } else {
                        "No files"
                    }))
                })
                .when(
                    group.file_count > members.len() as u64 && !members.is_empty(),
                    |copies| {
                        copies.child(ui::caption(format!(
                            "Showing {} of {} files",
                            members.len(),
                            group.file_count
                        )))
                    },
                );
        div().flex().flex_col().child(row).child(ui::enter(
            ("group-copies", group_id as usize),
            6.,
            copies,
        ))
    }

    /// One file inside an open group: thumbnail, path, risk and the Keep pill.
    #[allow(clippy::too_many_arguments)]
    fn member_row(
        &self,
        index: usize,
        member: &Member,
        exact: bool,
        queue: &Cleanup,
        locked: bool,
        cx: &Context<Workspace>,
    ) -> Div {
        let file = &member.file;
        let kept = self.keeper.as_ref() == Some(&file.path);
        let risk = assess_risk(&file.path, file.read_only);
        let evidence = match &member.evidence {
            Some(Evidence::Exact(evidence)) => format!("SHA-256 {}…", hex(&evidence.hash[..8])),
            Some(Evidence::Similar(_)) if index == 0 => "Reference image".into(),
            Some(Evidence::Similar(evidence)) => {
                format!("{} of 64 bits differ", evidence.distance)
            }
            _ => String::new(),
        };
        // GPUI receives a bounded thumbnail, never a live filesystem path.
        let thumbnail = member.preview.as_ref().map(|preview| {
            div()
                .flex_none()
                .size(px(32.))
                .rounded(px(10.))
                .overflow_hidden()
                .bg(color(ui::WHITE))
                .child(
                    img(Arc::clone(preview))
                        .object_fit(ObjectFit::Cover)
                        .size_full(),
                )
        });
        let keep_path = file.path.clone();
        // A queued copy cannot become the kept one; its queue entry names another keeper.
        let keepable = kept || queue.queued_id(&file.path).is_none();
        let keep = {
            let pill = div()
                .id(("keep", index))
                .flex_none()
                .px(px(12.))
                .py(px(4.))
                .rounded_full()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .map(|pill| {
                    if kept {
                        pill.bg(color(ui::WARM_INK)).text_color(color(ui::WHITE))
                    } else {
                        pill.bg(color(ui::WHITE))
                            .text_color(color(ui::MUTED))
                            .shadow(ui::soft_shadow())
                            .hover(|pill| pill.text_color(color(ui::WARM_INK)))
                    }
                })
                .child(if kept { "Keeping" } else { "Keep" });
            if kept {
                ui::with_tooltip(pill.cursor_default(), "Keeping: this copy stays")
            } else if keepable {
                ui::with_tooltip(pill, "Keep this one instead; it stays when the others move")
                    .on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.review.keeper = Some(keep_path.clone());
                        cx.notify();
                    }))
            } else {
                ui::with_tooltip(
                    pill.opacity(0.45).cursor_default(),
                    "Take it out of the queue before keeping it",
                )
            }
        };
        let copy_check = self.copy_checkbox(index, member, exact, kept, queue, locked, cx);
        // In a narrow window the labels and Keep wrap onto a second line, right-aligned,
        // instead of pushing Keep out of the card; the path keeps at least 120 px.
        let labels = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .ml_auto()
            .when(!exact && !evidence.is_empty(), |labels| {
                labels.child(ui::caption(evidence.clone()).flex_none())
            })
            .children(
                queue
                    .notes
                    .get(&file.path)
                    .map(|reason| ui::claude_chip(("member-claude", index), reason)),
            )
            .children(risk_chip(
                ("member-risk", index).into(),
                risk.tier,
                risk.reason,
            ))
            .child(keep);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(10.))
            .gap_y(px(6.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(16.))
            .bg(color(ui::WARM_SUBTLE))
            .child(copy_check)
            .children(thumbnail)
            .child(ui::with_tooltip(
                div()
                    .id(("member-path", index))
                    .flex_1()
                    .min_w(px(120.))
                    .font_family(ui::PATH_FONT)
                    .text_xs()
                    .text_color(color(ui::TEXT))
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(file.path.display().to_string()),
                match &member.preview_error {
                    Some(error) => format!("{}\n{evidence}\n{error}", file.path.display()),
                    None => format!("{}\n{evidence}", file.path.display()),
                },
            ))
            .child(labels)
    }

    /// Previous / Next for paged groups and folders, or nothing when one page holds all.
    fn pager(&self, cx: &Context<Workspace>) -> Option<Div> {
        if self.offset == 0 && !self.has_next {
            return None;
        }
        let previous = self.offset.saturating_sub(u64::from(PAGE_SIZE));
        let next = self.offset + u64::from(PAGE_SIZE);
        let shown = match self.kind {
            ReviewKind::EmptyFolders => self.empty_folders.len(),
            _ => self.groups.len(),
        } as u64;
        let page_button =
            |id: &'static str, label: &'static str, enabled: bool, offset: u64| {
                let button = ui::button(id, label, Variant::Ghost, enabled, true);
                if enabled {
                    button.on_click(cx.listener(move |workspace, _, _, cx| {
                        workspace.review.load_groups(offset, cx)
                    }))
                } else {
                    button
                }
            };
        Some(
            footer(format!("{}–{}", self.offset + 1, self.offset + shown))
                .child(page_button(
                    "findings-previous",
                    "Previous",
                    !self.loading && self.offset > 0,
                    previous,
                ))
                .child(page_button(
                    "findings-next",
                    "Next",
                    !self.loading && self.has_next,
                    next,
                )),
        )
    }
}

/// A finding as a number, for keying its list's entrance.
fn finding_key(finding: Finding) -> usize {
    match finding {
        Finding::Kind(kind) => kind as usize,
        Finding::Rule(rule) => 100 + rule,
    }
}

const LOCKED: &str = "Wait for the scan, analysis or cleanup to finish";

#[derive(Default)]
struct Rows {
    items: Vec<Div>,
    /// What Queue all would add, when the finding allows it.
    queue_all: Option<Vec<(PathBuf, Option<PathBuf>)>>,
    footer: Option<Div>,
}

/// Paths not yet queued and not protected, for Queue all.
fn queueable<'a>(
    paths: impl Iterator<Item = (&'a PathBuf, bool)>,
    queue: &Cleanup,
) -> Vec<(PathBuf, Option<PathBuf>)> {
    paths
        .filter(|(path, read_only)| {
            queue.queued_id(path).is_none()
                && assess_risk(path, *read_only).tier != RiskTier::Protected
        })
        .map(|(path, _)| (path.clone(), None))
        .collect()
}

fn checkbox(
    id: impl Into<ElementId>,
    on: bool,
    blocked: Option<&'static str>,
    hint: &'static str,
    toggle: Toggle,
    scan: &SavedScan,
    cx: &Context<Workspace>,
) -> AnyElement {
    let check = ui::checkbox(id, on);
    if let Some(reason) = blocked {
        return ui::with_tooltip(check.opacity(0.45).cursor_default(), reason).into_any_element();
    }
    let scan = scan.clone();
    ui::with_tooltip(check, hint)
        .on_click(cx.listener(move |workspace, _, _, cx| match &toggle {
            Toggle::Queue(items) => workspace.queue_cleanup(scan.clone(), items.clone(), cx),
            Toggle::Unqueue(ids) => workspace.remove_cleanup(ids.clone(), cx),
            Toggle::QueueGroup(group_id) => workspace.queue_duplicate_group(*group_id, cx),
            Toggle::QueuePicked(paths) => workspace.queue_picked(scan.clone(), paths.clone(), cx),
        }))
        .into_any_element()
}

/// A list row: checkbox, name over one muted detail line, an optional chip and the size.
fn item_row(
    check: AnyElement,
    name: AnyElement,
    detail: String,
    chip: Option<AnyElement>,
    size: String,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(14.))
        .py(px(12.))
        .child(check)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(name)
                .child(
                    div()
                        .text_xs()
                        .text_color(color(ui::MUTED))
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(detail),
                ),
        )
        .children(chip)
        .child(div().flex_none().text_size(px(13.)).child(size))
}

fn name_line(name: String) -> Div {
    div()
        .font_weight(FontWeight::MEDIUM)
        .text_ellipsis()
        .whitespace_nowrap()
        .overflow_hidden()
        .child(name)
}

/// A small chip for risky tiers; low-risk items need no label.
fn risk_chip(id: ElementId, tier: RiskTier, reason: &'static str) -> Option<AnyElement> {
    let (label, tone) = match tier {
        RiskTier::Protected => ("Protected", Tone::Danger),
        RiskTier::High => ("High risk", Tone::Check),
        RiskTier::Unknown => ("Unknown risk", Tone::Neutral),
        RiskTier::Low => return None,
    };
    Some(
        ui::with_tooltip(div().id(id).child(ui::tone_chip(label, tone)), reason).into_any_element(),
    )
}

fn footer(text: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(14.))
        .py(px(10.))
        .child(ui::caption(text).flex_1())
}

fn empty_card(text: &'static str) -> Div {
    ui::soft_card()
        .px(px(8.))
        .py(px(32.))
        .text_size(px(13.))
        .text_color(color(ui::MUTED))
        .text_center()
        .child(text)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn parent(path: &Path) -> String {
    path.parent()
        .map_or_else(String::new, |parent| parent.display().to_string())
}

impl Review {
    /// What ticking the open group queues: exact copies with their kept one, or similar
    /// images as your own picks.
    fn queue_others_toggle(&self, queue: &Cleanup) -> Toggle {
        let others = self.unqueued_others(queue);
        if self.kind == ReviewKind::ExactDuplicates {
            Toggle::Queue(others)
        } else {
            Toggle::QueuePicked(others.into_iter().map(|(path, _)| path).collect())
        }
    }

    /// One copy's checkbox in an open group. The kept copy has none.
    #[allow(clippy::too_many_arguments)]
    fn copy_checkbox(
        &self,
        index: usize,
        member: &Member,
        exact: bool,
        kept: bool,
        queue: &Cleanup,
        locked: bool,
        cx: &Context<Workspace>,
    ) -> AnyElement {
        let path = &member.file.path;
        if kept {
            return ui::with_tooltip(
                div().id(("copy-kept", index)).size(px(20.)).flex_none(),
                "The copy you keep",
            )
            .into_any_element();
        }
        let queued = queue.queued_id(path);
        let protected = assess_risk(path, member.file.read_only).tier == RiskTier::Protected;
        let blocked = if locked {
            Some(LOCKED)
        } else if protected && queued.is_none() {
            Some("Protected: cleanup is blocked for this item")
        } else if exact && self.keeper.is_none() && queued.is_none() {
            Some("Choose the copy to keep first")
        } else {
            None
        };
        let toggle = match queued {
            Some(id) => Toggle::Unqueue(vec![id]),
            None if exact => Toggle::Queue(vec![(path.clone(), self.keeper.clone())]),
            None => Toggle::QueuePicked(vec![path.clone()]),
        };
        let hint = if queued.is_some() {
            "Take this copy out of the queue"
        } else {
            "Queue just this copy"
        };
        let Some(scan) = &self.scan else {
            return div().into_any_element();
        };
        checkbox(
            ("copy-check", index),
            queued.is_some(),
            blocked,
            hint,
            toggle,
            scan,
            cx,
        )
    }

    /// The open group's copies to queue with its kept one: not the keeper, not protected
    /// and not queued yet.
    fn unqueued_others(&self, queue: &Cleanup) -> Vec<(PathBuf, Option<PathBuf>)> {
        let Some(keeper) = &self.keeper else {
            return Vec::new();
        };
        self.members
            .iter()
            .filter(|member| &member.file.path != keeper)
            .filter(|member| {
                assess_risk(&member.file.path, member.file.read_only).tier != RiskTier::Protected
            })
            .filter(|member| queue.queued_id(&member.file.path).is_none())
            .map(|member| (member.file.path.clone(), Some(keeper.clone())))
            .collect()
    }
}

impl Workspace {
    /// Queues a group's other copies, keeping its default one (the oldest exact copy, the
    /// largest similar image). A closed group opens first and queues once it has loaded.
    pub(in crate::workspace) fn queue_duplicate_group(
        &mut self,
        group_id: u64,
        cx: &mut Context<Self>,
    ) {
        let review = &mut self.review;
        if review.selected_group == Some(group_id) && !review.loading {
            if review.keeper.is_none() {
                review.keeper = super::default_keeper(review.kind, &review.members);
            }
            self.queue_open_group(cx);
            return;
        }
        if review.selected_group != Some(group_id) {
            review.select_group(group_id, cx);
        }
        self.review.queue_when_loaded = Some(group_id);
    }

    /// Queues the open group's other copies with its kept one.
    pub(in crate::workspace) fn queue_open_group(&mut self, cx: &mut Context<Self>) {
        let Some(scan) = self.review.scan.clone() else {
            return;
        };
        match self.review.queue_others_toggle(&self.cleanup) {
            Toggle::Queue(items) => self.queue_cleanup(scan, items, cx),
            Toggle::QueuePicked(paths) => self.queue_picked(scan, paths, cx),
            Toggle::Unqueue(_) | Toggle::QueueGroup(_) => {}
        }
    }
}
