//! The hourglass logo. While a scan or analysis runs it breathes: the same logo fades
//! gently down and back up. It is the one image that is already loaded, so it always
//! shows; the thin rainbow along the window's top edge carries the progress.

use std::f32::consts::TAU;
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, IntoElement, ParentElement as _, Styled as _, div,
    img, px,
};

/// One breath: down and back up.
const BREATH: Duration = Duration::from_millis(1600);
/// How faint the logo gets at the bottom of a breath.
const FAINTEST: f32 = 0.45;

/// The logo at `size` px; while `busy`, it breathes. `id` keeps two breathing logos
/// (top bar and loading screen) apart.
pub(super) fn logo(id: &'static str, size: f32, busy: bool) -> AnyElement {
    let glass = div()
        .size(px(size))
        .flex_none()
        .child(img(crate::assets::CLINICAL_LOGO).size(px(size)));
    if !busy {
        return glass.into_any_element();
    }
    glass
        .with_animation(id, Animation::new(BREATH).repeat(), |glass, progress| {
            glass.opacity(opacity(progress))
        })
        .into_any_element()
}

/// The logo's opacity `progress` (0..1) through a breath: a cosine, so it eases out of full
/// strength, slows at its faintest and eases back, and the loop has no seam.
fn opacity(progress: f32) -> f32 {
    let depth = (1. - (TAU * progress).cos()) / 2.;
    1. - (1. - FAINTEST) * depth
}

#[cfg(test)]
mod tests {
    use super::{FAINTEST, opacity};

    #[test]
    fn breathes_from_full_to_faint_and_back_without_a_seam() {
        assert!((opacity(0.) - 1.).abs() < 1e-6);
        assert!((opacity(0.5) - FAINTEST).abs() < 1e-6);
        assert!((opacity(1.) - opacity(0.)).abs() < 1e-6);
        assert!(opacity(0.25) < 1. && opacity(0.25) > FAINTEST);
    }
}
