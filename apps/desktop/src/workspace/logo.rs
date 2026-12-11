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
fn frame(progress: f32) -> String {
    let half = progress * 2.0;
    let base_angle = if half < 1.0 { 0.0 } else { 180.0 };
    let phase = half.fract();
    let (drained, turn) = if phase < DRAIN {
        (smooth(phase / DRAIN), 0.0)
    } else {
        (1.0, smooth((phase - DRAIN) / (1.0 - DRAIN)))
    };
    let angle = base_angle + 180.0 * turn;
    // Top chamber spans y 2..12 and the bottom one 12..22; the glass outline clips both.
    let top = 2.0 + 10.0 * drained;
    let bottom = 10.0 * drained;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 24 24"><defs><clipPath id="glass"><path d="{GLASS}"/></clipPath><filter id="blend" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="3.2"/></filter></defs><g transform="rotate({angle:.2} 12 12)"><g clip-path="url(#glass)">{COLOURS}<rect x="0" y="{top:.2}" width="24" height="{top_height:.2}" fill="#0A0A0B" opacity="0.85"/><rect x="0" y="{bottom_y:.2}" width="24" height="{bottom_height:.2}" fill="#0A0A0B" opacity="0.85"/></g></g></svg>"##,
        // An empty chamber keeps a hairline: SVG rejects a zero-height rect, with a warning.
        top_height = (12.0 - top).max(0.01),
        bottom_y = 22.0 - bottom,
        bottom_height = bottom.max(0.01),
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
    fn sand_drains_then_the_glass_turns_and_the_loop_closes() {
        let start = frame(0.0);
        assert!(start.contains("rotate(0.00 12 12)"));
        // Full top chamber, empty bottom.
        assert!(start.contains(r#"y="2.00" width="24" height="10.00""#));
        assert!(start.contains(r#"y="22.00" width="24" height="0.01""#));
        // The second half starts turned over, so the last frame meets the first.
        assert!(frame(0.5).contains("rotate(180.00 12 12)"));
        assert!(frame(0.999).contains("rotate(359"));
    }
}
