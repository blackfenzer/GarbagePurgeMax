//! The file details dialog's body: preview, name, size facts, and the evidence behind any
//! finding (risk, cleanup rule, large file, exact duplicate).

use std::sync::Arc;
use std::time::SystemTime;

use gpui_kit::{
    Div, FontWeight, Image, ObjectFit, ParentElement as _, Styled as _, StyledImage as _, div, img,
    px,
};
use scan_engine::{FileRecord, assess_risk, cleanup_candidate, file_type};
use scan_store::DuplicateEvidence;

use super::super::ui::{self, color};
use super::super::{open_file, scan::format_bytes};

pub(super) fn scanned_file(
    file: &FileRecord,
    threshold: u64,
    duplicate: Option<&DuplicateEvidence>,
    scanned_at: Option<SystemTime>,
    (actions_id, thumbnail): (&'static str, Option<Arc<Image>>),
) -> Div {
    let name = file.path.file_name().unwrap_or(file.path.as_os_str());
    let risk = assess_risk(&file.path, file.read_only);
    let extension = file
        .path
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned());
    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .text_size(px(13.))
        .children(thumbnail.map(|thumbnail| {
            div()
                .h(px(160.))
                .rounded(px(12.))
                .bg(color(ui::SURFACE))
                .p(px(8.))
                .child(img(thumbnail).object_fit(ObjectFit::Contain).size_full())
        }))
        .child(
            div()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_string_lossy().into_owned()),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .font_family(ui::PATH_FONT)
                        .text_size(px(11.))
                        .text_color(color(ui::MUTED))
                        .child(file.path.display().to_string()),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(ui::stat("Size", format_bytes(file.logical_bytes)))
                .child(ui::stat("Kind", file_type(&file.path)))
                .child(ui::stat(
                    "Extension",
                    extension.unwrap_or_else(|| "None".into()),
                )),
        )
        .child(open_file::buttons(actions_id, &file.path))
        .child(fact("Modified", timestamp(file.modified)))
        .child(fact("Created", timestamp(file.created)))
        .child(finding(risk.tier.label(), risk.reason.to_string()));
    if file.read_only {
        content = content.child(fact("Attributes", "Read-only".into()));
    }
    if let Some(candidate) = scanned_at.and_then(|time| cleanup_candidate(file, time)) {
        content = content.child(finding(
            &format!("Review candidate · {}", candidate.kind.label()),
            format!(
                "{} Metadata evidence only; this does not establish that the file is safe \
                 to remove.",
                candidate.evidence
            ),
        ));
    }
    if file.logical_bytes >= threshold {
        content = content.child(finding(
            "Large file",
            format!(
                "The logical size meets the scan’s {} threshold.",
                format_bytes(threshold)
            ),
        ));
    }
    if let Some(duplicate) = duplicate {
        let hash = duplicate
            .hash
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        content = content.child(finding(
            "Exact duplicate",
            format!(
                "{} distinct files had matching contents when scanned. SHA-256 {hash}",
                duplicate.file_count
            ),
        ));
    }
    content
}

/// A caption beside its value.
fn fact(label: &'static str, value: String) -> Div {
    div()
        .flex()
        .justify_between()
        .gap(px(12.))
        .child(ui::caption(label))
        .child(div().text_color(color(ui::INK)).child(value))
}

/// A finding's title over its muted explanation.
fn finding(title: &str, detail: String) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(10.))
        .rounded(px(ui::CONTROL_RADIUS))
        .bg(color(ui::SURFACE))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(title.to_string()),
        )
        .child(div().text_xs().text_color(color(ui::MUTED)).child(detail))
}

fn timestamp(time: Option<SystemTime>) -> String {
    time.and_then(|time| jiff::Timestamp::try_from(time).ok())
        .map(|time| time.strftime("%F %H:%M UTC").to_string())
        .unwrap_or_else(|| "Unavailable".into())
}
