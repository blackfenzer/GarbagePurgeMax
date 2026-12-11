//! Terms of use, shown over either layout on first open until accepted. Accepting saves
//! `TERMS_VERSION` in the preferences file; raise it when the terms change to ask again.

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::Workspace;
use super::ui::{self, Variant, color};

pub(super) const TERMS_VERSION: u32 = 1;

const TERMS: [(&str, &str); 5] = [
    (
        "What it does",
        "Storage Clinic scans folders you choose on this computer to show what uses space and to \
         find duplicates, similar images and cleanup candidates. Scanning only reads files.",
    ),
    (
        "Your data stays here",
        "Scan results, history and settings are saved only on this computer. The app sends \
         nothing anywhere; Check for updates contacts GitHub only when you click it.",
    ),
    (
        "You decide what moves",
        "Nothing moves without your confirmation. Confirmed items go to the system Trash or \
         Recycle Bin, never straight to permanent deletion, and can be restored from Recovery \
         History until the Trash is emptied.",
    ),
    (
        "Check before you clean",
        "Findings, risk labels and similar-image matches are suggestions. You are responsible \
         for what you choose to move. Keep backups of anything important.",
    ),
    (
        "No warranty",
        "This is unsigned development software provided \"as is\", without warranty of any \
         kind. The authors are not liable for data loss or other damage from its use.",
    ),
];

impl Workspace {
    pub(super) fn terms_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.preferences.terms_accepted >= TERMS_VERSION {
            return None;
        }
        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .text_size(px(13.))
            .child(
                div()
                    .text_color(color(ui::MUTED))
                    .child("Please read and accept these terms to use Storage Clinic."),
            )
            .children(TERMS.iter().map(|(heading, text)| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(ui::INK))
                            .child(*heading),
                    )
                    .child(div().text_color(color(ui::TEXT)).child(*text))
            }));
        let footer = div()
            .flex()
            .gap(px(8.))
            .child(
                ui::button(
                    "terms-decline",
                    "Decline and quit",
                    Variant::Ghost,
                    true,
                    true,
                )
                .on_click(|_, _, cx| cx.quit()),
            )
            .child(
                ui::button("terms-accept", "I agree", Variant::Primary, true, true)
                    .on_click(cx.listener(|workspace, _, _, cx| workspace.accept_terms(cx))),
            );
        // The terms have no close button: they are accepted or the app quits.
        Some(ui::modal(
            "terms",
            "Terms of use",
            520.,
            body,
            Some(footer.into_any_element()),
            div().id("terms-no-close"),
        ))
    }

    pub(super) fn accept_terms(&mut self, cx: &mut Context<Self>) {
        self.preferences.terms_accepted = TERMS_VERSION;
        self.preferences.save();
        cx.notify();
    }
}
