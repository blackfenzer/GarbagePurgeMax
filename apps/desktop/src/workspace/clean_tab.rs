//! The Clean up tab: what can go. Findings on the left, the selected finding's items in the
//! middle and the queue tray on the right. Only the middle list scrolls.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::Workspace;

pub(super) fn render(workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let locked = workspace.cleanup_blocked();
    // The findings and the queue stay put; only the list between them scrolls.
    let side = |id: &'static str, width: f32| {
        div()
            .id(id)
            .flex_none()
            .w(px(width))
            .h_full()
            .overflow_y_scroll()
            .pt(px(16.))
            .pb(px(24.))
    };
    div()
        .flex()
        .size_full()
        .child(
            side("clean-up-findings", 300.)
                .pl(px(20.))
                .pr(px(8.))
                .child(workspace.review.render_nav(cx)),
        )
        .child(
            div()
                .id("clean-up-list")
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .overflow_y_scroll()
                .pt(px(16.))
                .px(px(8.))
                .pb(px(24.))
                .child(workspace.review.render_list(&workspace.cleanup, locked, cx)),
        )
        .child(
            side("clean-up-queue", 336.)
                .pl(px(8.))
                .pr(px(20.))
                .child(workspace.cleanup.render_tray(locked, cx)),
        )
        .into_any_element()
}
