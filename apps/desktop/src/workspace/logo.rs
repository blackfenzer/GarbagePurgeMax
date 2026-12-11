//! The hourglass logo and its scanning animation: dark sand drains from the top chamber
//! into the bottom one, then the glass turns over, and again, until the scan finishes.
//! The frames are SVGs rendered once and reused, so the animation costs no layout work.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, Image, ImageFormat, IntoElement, ParentElement as _,
    Styled as _, div, img, px,
};

/// Frames per full cycle: two drains and two half turns, so the loop ends where it began.
const FRAMES: usize = 96;
const CYCLE: Duration = Duration::from_millis(4800);
/// The share of each half cycle spent draining; the rest turns the glass over.
const DRAIN: f32 = 0.7;

/// The hourglass outline and the logo's blended colours, as in `assets/brand/clinical.svg`.
const GLASS: &str = "M5.5 2h13a1 1 0 0 1 1 1v1.4a1 1 0 0 1-.3.7l-5.8 5.9a1.4 1.4 0 0 0 0 2l5.8 5.9a1 1 0 0 1 .3.7V21a1 1 0 0 1-1 1h-13a1 1 0 0 1-1-1v-1.4a1 1 0 0 1 .3-.7l5.8-5.9a1.4 1.4 0 0 0 0-2L4.8 5.1a1 1 0 0 1-.3-.7V3a1 1 0 0 1 1-1z";
const COLOURS: &str = r##"<rect width="24" height="24" fill="#B98AFF"/><g filter="url(#blend)"><circle cx="5" cy="7" r="7" fill="#5B8CFF"/><circle cx="20" cy="8" r="6.5" fill="#FF6FB5"/><circle cx="16" cy="21" r="7" fill="#FFA65C"/><circle cx="5" cy="20" r="5" fill="#C77DFF"/><circle cx="11" cy="5" r="3.5" fill="#FFFFFF" opacity="0.7"/></g>"##;

static FRAME_IMAGES: LazyLock<Vec<Arc<Image>>> = LazyLock::new(|| {
    (0..FRAMES)
        .map(|index| {
            let svg = frame(index as f32 / FRAMES as f32);
            Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
        })
        .collect()
});

/// The logo at `size` px; while `busy`, the sand runs. `id` keeps two animated logos
/// (top bar and loading screen) apart.
pub(super) fn logo(id: &'static str, size: f32, busy: bool) -> AnyElement {
    if !busy {
        return img(crate::assets::CLINICAL_LOGO)
            .size(px(size))
            .flex_none()
            .into_any_element();
    }
    div()
        .size(px(size))
        .flex_none()
        .with_animation(
            id,
            Animation::new(CYCLE).repeat(),
            move |glass, progress| {
                let index = ((progress * FRAMES as f32) as usize).min(FRAMES - 1);
                glass.child(img(FRAME_IMAGES[index].clone()).size(px(size)))
            },
        )
        .into_any_element()
}

/// The SVG for `progress` (0..1) through the cycle.
///
/// Sand is placed where it looks to be, top or bottom, and then mapped into the drawing:
/// in the second half the glass has turned over (180°), so the chamber that looks like the
/// top is the drawing's bottom. Each half drains top to bottom, then turns over, so every
/// drain runs downward like real sand and the loop ends where it began.
fn frame(progress: f32) -> String {
    let half = progress * 2.0;
    let turned_over = half >= 1.0;
    let phase = half.fract();
    let (drained, turn) = if phase < DRAIN {
        (smooth(phase / DRAIN), 0.0)
    } else {
        (1.0, smooth((phase - DRAIN) / (1.0 - DRAIN)))
    };
    let angle = if turned_over { 180.0 } else { 0.0 } + 180.0 * turn;
    // As seen: the top chamber (y 2..12) empties from its top down to the neck while the
    // bottom one (y 12..22) fills from the floor up.
    let seen_top = (2.0 + 10.0 * drained, 12.0);
    let seen_bottom = (22.0 - 10.0 * drained, 22.0);
    let in_drawing = |(from, to): (f32, f32)| {
        if turned_over {
            (24.0 - to, 24.0 - from)
        } else {
            (from, to)
        }
    };
    let rect = |(from, to): (f32, f32)| {
        // An empty chamber keeps a hairline: SVG rejects a zero-height rect, with a warning.
        format!(
            r##"<rect x="0" y="{from:.2}" width="24" height="{:.2}" fill="#0A0A0B" opacity="0.85"/>"##,
            (to - from).max(0.01)
        )
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 24 24"><defs><clipPath id="glass"><path d="{GLASS}"/></clipPath><filter id="blend" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="3.2"/></filter></defs><g transform="rotate({angle:.2} 12 12)"><g clip-path="url(#glass)">{COLOURS}{}{}</g></g></svg>"##,
        rect(in_drawing(seen_top)),
        rect(in_drawing(seen_bottom)),
    )
}

/// Eases in and out, so the sand starts and settles gently.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::frame;

    #[test]
    fn sand_always_drains_downward_and_the_loop_closes() {
        let start = frame(0.0);
        assert!(start.contains("rotate(0.00 12 12)"));
        // Full top chamber, empty bottom.
        assert!(start.contains(r#"y="2.00" width="24" height="10.00""#));
        assert!(start.contains(r#"y="22.00" width="24" height="0.01""#));
        // After the first turn the glass is upside down, so the drawing's bottom chamber is
        // the one on top: it starts full and the drawing's top one starts empty.
        let turned = frame(0.5);
        assert!(turned.contains("rotate(180.00 12 12)"));
        assert!(turned.contains(r#"y="12.00" width="24" height="10.00""#));
        assert!(turned.contains(r#"y="2.00" width="24" height="0.01""#));
        // Just before the first turn ends, the sand sits in the drawing's bottom chamber,
        // which matches the turned-over start.
        assert!(frame(0.49).contains(r#"y="12.00" width="24" height="10.00""#));
        assert!(frame(0.999).contains("rotate(359"));
    }
}
