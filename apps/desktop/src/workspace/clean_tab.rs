//! The Clean up tab: what can go. Findings on the left, the selected finding's items in the
//! middle and the queue tray on the right. Only the middle list scrolls.

use std::sync::atomic::Ordering;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::Workspace;
use super::scan::count;
use super::ui::{self, Variant, color};

/// `gutter` is the page's side margin for the window's width.
pub(super) fn render(workspace: &Workspace, gutter: f32, cx: &Context<Workspace>) -> AnyElement {
    let locked = workspace.cleanup_blocked();
    // The findings and the queue stay put; only the list between them scrolls.
    let side = |id: &'static str, width: f32| {
        div()
            .id(id)
            .flex_none()
            .w(px(width))
            .h_full()
            .overflow_y_scroll()
            .pt(px(ui::SAFE_TOP))
            .pb(px(ui::SAFE_BOTTOM))
    };
    div()
        .flex()
        .size_full()
        .child(
            side("clean-up-findings", 280. + ui::SHADOW_ROOM - 12. + gutter)
                .pl(px(gutter.max(ui::SHADOW_ROOM)))
                .pr(px(ui::SHADOW_ROOM))
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(workspace.review.render_nav(cx))
                .child(image_check(workspace, cx)),
        )
        .child(
            div()
                .id("clean-up-list")
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .overflow_y_scroll()
                .pt(px(ui::SAFE_TOP))
                // Room for the cards' soft shadows, which a scroll area would clip.
                .px(px(ui::SHADOW_ROOM))
                .pb(px(ui::SAFE_BOTTOM))
                .child(workspace.review.render_list(&workspace.cleanup, locked, cx)),
        )
        .child(
            side("clean-up-queue", 316. + ui::SHADOW_ROOM - 12. + gutter)
                .pl(px(ui::SHADOW_ROOM))
                .pr(px(gutter.max(ui::SHADOW_ROOM)))
                .child(workspace.cleanup.render_tray(locked, cx)),
        )
        .into_any_element()
}

/// The image check's button height; its rainbow ring rounds to match.
const CHECK_HEIGHT: f32 = 36.;

/// The duplicate and similar-image check as its own card: when it last ran, a button to run
/// it now, and its progress with Stop while it runs.
fn image_check(workspace: &Workspace, cx: &Context<Workspace>) -> Div {
    let saved = workspace.results.saved_scan().cloned();
    let header = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(34.))
                .rounded_full()
                .bg(color(0xfdf1e3))
                .text_color(color(0xc2620e))
                .child(Icon::new(IconName::Images).small()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Image check"),
        )
        .child(ui::info_hint(
            "image-check-why",
            "Finds duplicates and look-alike photos. Reads every image and file that may have \
             a copy, so it takes longer than a scan. It only reads; nothing moves. Change how \
             many images it reads at once in Settings.",
        ));
    let card = ui::soft_card()
        .flex()
        .flex_col()
        .gap(px(14.))
        .p(px(18.))
        .child(header);

    if let Some(analysis) = &workspace.scan.analysis {
        let progress = &analysis.progress;
        let (label, done, total) = if progress.comparing_images.load(Ordering::Relaxed) {
            (
                "Comparing images",
                progress.images_done.load(Ordering::Relaxed) as u64,
                progress.images_total.load(Ordering::Relaxed) as u64,
            )
        } else {
            (
                "Checking for copies",
                progress.candidates_checked.load(Ordering::Relaxed),
                progress.candidates_total.load(Ordering::Relaxed),
            )
        };
        let fraction = if total == 0 {
            0.
        } else {
            done as f32 / total as f32
        };
        let stop = if analysis.cancelling {
            ui::button("image-check-stop", "Stopping…", Variant::Ghost, false, true)
        } else {
            ui::button("image-check-stop", "Stop", Variant::Ghost, true, true)
                .on_click(cx.listener(|workspace, _, _, cx| workspace.cancel_analysis(cx)))
        }
        .rounded(px(ui::PILL));
        return card
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_xs()
                    .text_color(color(ui::MUTED))
                    .child(format!("{label}…"))
                    .child(format!("{done} of {total}")),
            )
            .child(div().flex().child(ui::rainbow_meter(fraction, 6.)))
            .child(stop);
    }

    let status = match &saved {
        None => "Scan a folder first".to_string(),
        Some(scan) if scan.similar_images_analyzed => format!(
            "Last check: {} and {}",
            count(scan.duplicate_group_count, "copy group"),
            count(scan.similar_group_count, "look-alike group"),
        ),
        Some(_) => "Not checked yet for this scan".to_string(),
    };
    let enabled = saved.is_some() && workspace.can_start_scan();
    let analyzed = saved
        .as_ref()
        .is_some_and(|scan| scan.similar_images_analyzed);
    let run = ui::rainbow_button("image-check-run", "", enabled, false)
        .h(px(CHECK_HEIGHT))
        .py_0()
        .rounded(px(CHECK_HEIGHT / 2.))
        .child(Icon::new(IconName::Images).small())
        .child(
            if saved
                .as_ref()
                .is_some_and(|scan| scan.similar_images_analyzed)
            {
                "Check again"
            } else {
                "Check images"
            },
        );
    let run = if enabled {
        run.on_click(cx.listener(move |workspace, _, _, cx| {
            if let Some(scan) = saved.clone() {
                workspace.start_analysis(scan, cx);
            }
        }))
    } else {
        run
    };
    card.child(ui::caption(status))
        // The last run's note only adds something when it did not finish.
        .children(
            workspace
                .scan
                .analysis_note
                .clone()
                .filter(|_| !analyzed)
                .map(ui::caption),
        )
        .child(ui::rainbow_ring(
            CHECK_HEIGHT / 2. + 1.5,
            run.w_full().justify_center(),
        ))
}
