//! The Clean up tab: what can go. Findings on the left, the selected finding's items in the
//! middle and the queue tray on the right; the row wraps on narrow windows.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::Workspace;

pub(super) fn render(workspace: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let locked = workspace.cleanup_blocked();
    div()
        .id("clean-up-tab")
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(16.))
                .pt(px(16.))
                .px(px(20.))
                .pb(px(24.))
                .child(workspace.review.render_nav(cx))
                .child(workspace.review.render_list(&workspace.cleanup, locked, cx))
                .child(workspace.cleanup.render_tray(locked, cx)),
        )
        .into_any_element()
}
