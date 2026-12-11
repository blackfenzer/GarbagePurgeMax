//! Terms of use, shown over either layout on first open until accepted. Accepting saves
//! `TERMS_VERSION` in the preferences file; raise it when the terms change to ask again.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::{AnyElement, Context, ParentElement as _, Styled as _, div};

use super::{Workspace, trash};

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
        let muted = cx.theme().muted_foreground;
        let mut body = div().flex().flex_col().gap_3().text_sm().child(
            div()
                .text_color(muted)
                .child("Please read and accept these terms to use Storage Clinic."),
        );
        for (heading, text) in TERMS {
            body = body.child(
                div()
                    .child(
                        div()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(heading),
                    )
                    .child(div().text_color(muted).child(text)),
            );
        }
        let actions = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("terms-decline")
                    .outline()
                    .label("Decline and quit")
                    .on_click(|_, _, cx| cx.quit()),
            )
            .child(
                Button::new("terms-accept")
                    .primary()
                    .label("I agree")
                    .on_click(cx.listener(|workspace, _, _, cx| workspace.accept_terms(cx))),
            );
        Some(trash::modal(
            "terms",
            IconName::Info,
            "Terms of use",
            div().flex().flex_col().gap_4().child(body).child(actions),
            cx,
        ))
    }

    pub(super) fn accept_terms(&mut self, cx: &mut Context<Self>) {
        self.preferences.terms_accepted = TERMS_VERSION;
        self.preferences.save();
        cx.notify();
    }
}
