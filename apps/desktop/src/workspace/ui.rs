//! Clinical's hand-built components and design tokens. They follow the design canvas in
//! `docs/design/clinical.html` instead of the component library's defaults: hairline
//! borders, 10 px controls, 14 px cards, black primary actions and a blue-to-orange ring.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Div, ElementId, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, hsla, linear_color_stop, linear_gradient,
    point, px, rgb, rgba,
};

pub(super) const INK: u32 = 0x0a0a0b;
pub(super) const TEXT: u32 = 0x3f3f46;
pub(super) const MUTED: u32 = 0x6b6b76;
pub(super) const FAINT: u32 = 0xa1a1aa;
pub(super) const BORDER: u32 = 0xececef;
pub(super) const CONTROL_BORDER: u32 = 0xd4d4d8;
pub(super) const ROW_LINE: u32 = 0xf2f2f4;
pub(super) const WHITE: u32 = 0xffffff;
/// Side panels and stat cells.
pub(super) const SURFACE: u32 = 0xf7f7f8;
/// Hover, search field and inline confirmations.
pub(super) const SUBTLE: u32 = 0xfafafb;
/// Segmented-control track and empty meter.
pub(super) const TRACK: u32 = 0xf4f4f5;
/// A selected table row.
pub(super) const SELECTED: u32 = 0xf5f3ff;
/// Big "can go" and "frees" figures; GPUI cannot fill text with a gradient.
pub(super) const ACCENT_TEXT: u32 = 0x8b5cf6;
/// The ring and bar colours, left to right.
pub(super) const RAINBOW: [u32; 4] = [0x6e8bff, 0xb36bff, 0xff6fb5, 0xffa65c];

pub(super) const CARD_RADIUS: f32 = 14.;
pub(super) const CONTROL_RADIUS: f32 = 10.;

/// The warm, softer look: a paper canvas behind every page, white cards floating on soft
/// shadows instead of hairlines, pill-shaped controls, and the queue as one warm-black card.
pub(super) const CANVAS: u32 = 0xf8f5f0;
/// Rows inside a warm card, such as a group's copies.
pub(super) const WARM_SUBTLE: u32 = 0xf7f3ed;
/// Hover on the warm canvas.
pub(super) const WARM_HOVER: u32 = 0xefe9e0;
/// Separators inside a warm card.
pub(super) const WARM_LINE: u32 = 0xf1ece5;
/// Warm near-black for figures, selected pills and the queue card.
pub(super) const WARM_INK: u32 = 0x1f1a17;
/// Captions and secondary figures on a warm-black card.
pub(super) const ON_DARK_MUTED: u32 = 0xa8a29e;
/// Inset boxes on a warm-black card.
pub(super) const DARK_SUBTLE: u32 = 0x2c2622;
/// Separators on a warm-black card.
pub(super) const DARK_LINE: u32 = 0x3b342f;
pub(super) const SOFT_RADIUS: f32 = 22.;
/// How far `soft_shadow` reaches past a card's sides. A scroll area clips its content at
/// its edges, so columns of soft cards keep at least this much padding.
pub(super) const SHADOW_ROOM: f32 = 24.;
/// Room a page leaves above its content for the floating tab pill.
pub(super) const SAFE_TOP: f32 = 76.;
/// Room a page leaves below its content for the floating dock.
pub(super) const SAFE_BOTTOM: f32 = 92.;

/// The canvas fading to clear, from the window's edge inwards, so content scrolling under a
/// floating bar softens instead of meeting it at a hard line. `angle` 180 fades downwards
/// from the top edge; 0 fades upwards from the bottom edge.
pub(super) fn canvas_fade(angle: f32) -> gpui_kit::Background {
    let canvas: Hsla = color(CANVAS);
    linear_gradient(
        angle,
        linear_color_stop(canvas, 0.35),
        linear_color_stop(canvas.opacity(0.), 1.),
    )
}
/// Wider than any control, so corners round to a full pill. Not for `rainbow_ring`: give
/// that the ring's exact half height, or its fill and white centre round differently.
pub(super) const PILL: f32 = 999.;
/// The destructive action's warm red, and its hover.
pub(super) const DANGER: u32 = 0xd9472f;
pub(super) const DANGER_HOVER: u32 = 0xbf3a24;

/// A faint warm shadow: a tight contact line and a wide, soft lift.
pub(super) fn soft_shadow() -> Vec<BoxShadow> {
    let warm = |alpha| hsla(28. / 360., 0.35, 0.18, alpha);
    vec![
        BoxShadow {
            color: warm(0.05),
            offset: point(px(0.), px(1.)),
            blur_radius: px(2.),
            spread_radius: px(0.),
            inset: false,
        },
        BoxShadow {
            color: warm(0.06),
            offset: point(px(0.), px(10.)),
            blur_radius: px(30.),
            spread_radius: px(-6.),
            inset: false,
        },
    ]
}

/// A borderless white card on soft shadows, for the warm canvas.
pub(super) fn soft_card() -> Div {
    div()
        .rounded(px(SOFT_RADIUS))
        .bg(color(WHITE))
        .shadow(soft_shadow())
}

pub(super) fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// How long things take to ease in or out. GPUI draws animation frames in step with the
/// display, so this runs at up to 120 fps on a ProMotion screen and stops drawing when done.
pub(super) const MOTION: Duration = Duration::from_millis(280);

/// `element` eases in, from transparent and `rise` px lower, each time `id` changes; a
/// new id is a new entrance. The headless smoke window never advances animations, so there
/// it shows at rest.
pub(super) fn enter<E>(id: impl Into<ElementId>, rise: f32, element: E) -> AnyElement
where
    E: IntoElement + gpui_kit::Styled + 'static,
{
    if cfg!(feature = "ui-smoke") {
        return element.into_any_element();
    }
    element
        .with_animation(
            id,
            Animation::new(MOTION).with_easing(gpui_kit::ease_out_quint()),
            move |element, progress| element.opacity(progress).top(px((1. - progress) * rise)),
        )
        .into_any_element()
}

/// A popover or menu fading in as it drops 6 px into place. It moves by margin, not `top`,
/// because popovers are placed with `top` themselves.
pub(super) fn pop_in<E>(id: impl Into<ElementId>, element: E) -> AnyElement
where
    E: IntoElement + gpui_kit::Styled + 'static,
{
    if cfg!(feature = "ui-smoke") {
        return element.into_any_element();
    }
    element
        .with_animation(
            id,
            Animation::new(Duration::from_millis(180)).with_easing(gpui_kit::ease_out_quint()),
            |element, progress| element.opacity(progress).mt(px((progress - 1.) * 6.)),
        )
        .into_any_element()
}

/// How long a tarot-style card reveal takes: arrive, turn edge-on, turn face up.
const REVEAL: Duration = Duration::from_millis(640);

/// Where a tarot-style reveal stands `progress` (0..1) through: how far the card still is
/// to the right (1 = the full shift, 0 = in place), how much of its width shows (1 = all,
/// 0 = edge-on), and whether its back is up. It arrives back up, turns edge-on, then turns
/// face up; the turn follows a quarter circle each way, as a card's width does when turned.
pub(super) fn tarot(progress: f32) -> (f32, f32, bool) {
    const ARRIVE: f32 = 0.45;
    const EDGE_ON: f32 = 0.72;
    let t = progress.clamp(0., 1.);
    if t < ARRIVE {
        let arrived = t / ARRIVE;
        ((1. - arrived).powi(3), 1., true)
    } else if t < EDGE_ON {
        let turned = (t - ARRIVE) / (EDGE_ON - ARRIVE);
        (0., (turned * std::f32::consts::FRAC_PI_2).cos(), true)
    } else {
        let turned = (t - EDGE_ON) / (1. - EDGE_ON);
        (0., (turned * std::f32::consts::FRAC_PI_2).sin(), false)
    }
}

/// Deals `front` in like a tarot card each time `key` changes: it slides in from `shift`
/// px to the right showing `back`, turns edge-on and turns face up. GPUI cannot rotate an
/// element, so the turn is drawn: two canvas-coloured edges close in from the sides and
/// open again, and the back covers the front until the card is edge-on. Every layer runs on
/// its own animation with the same timing, started in the same frame, so they move as one.
pub(super) fn tarot_reveal(
    key: usize,
    shift: f32,
    front: impl IntoElement,
    back: impl IntoElement,
) -> AnyElement {
    if cfg!(feature = "ui-smoke") {
        return front.into_any_element();
    }
    let timing = || Animation::new(REVEAL);
    let edge = |id: &'static str| {
        div()
            .absolute()
            .top(px(-1.))
            .bottom(px(-1.))
            .bg(color(CANVAS))
            .map(|edge| {
                if id == "tarot-left" {
                    edge.left(px(-1.))
                } else {
                    edge.right(px(-1.))
                }
            })
            .with_animation((id, key), timing(), |edge, progress| {
                edge.w(gpui_kit::relative((1. - tarot(progress).1) / 2.))
            })
    };
    div()
        .relative()
        .child(front)
        .child(div().absolute().inset_0().child(back).with_animation(
            ("tarot-back", key),
            timing(),
            |back, progress| back.opacity(if tarot(progress).2 { 1. } else { 0. }),
        ))
        .child(edge("tarot-left"))
        .child(edge("tarot-right"))
        .with_animation(("tarot-card", key), timing(), move |card, progress| {
            card.left(px(tarot(progress).0 * shift))
        })
        .into_any_element()
}

/// `element` eases out, fading and sinking `drop` px, for something about to be removed.
pub(super) fn leave<E>(id: impl Into<ElementId>, drop: f32, element: E) -> AnyElement
where
    E: IntoElement + gpui_kit::Styled + 'static,
{
    if cfg!(feature = "ui-smoke") {
        return element.into_any_element();
    }
    element
        .with_animation(
            id,
            Animation::new(MOTION).with_easing(gpui_kit::ease_in_out),
            move |element, progress| element.opacity(1. - progress).top(px(progress * drop)),
        )
        .into_any_element()
}

/// A hairline-bordered white card.
pub(super) fn card() -> Div {
    div()
        .rounded(px(CARD_RADIUS))
        .border_1()
        .border_color(color(BORDER))
        .bg(color(WHITE))
}

/// A small grey caption such as a column header or a stat label.
pub(super) fn caption(text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(color(MUTED)).child(text.into())
}

/// A section heading inside a card or dialog.
pub(super) fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(HEADING_FONT)
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(INK))
        .child(text.into())
}

/// Pages stop widening here; wider windows centre them.
const MAX_PAGE_WIDTH: f32 = 1440.;

/// A full-width page's side margin for a window `width` wide: about 3.5% of it, at least
/// 20 px, and enough to centre the page once the window passes `MAX_PAGE_WIDTH`.
pub(super) fn page_gutter(width: f32) -> f32 {
    (width * 0.035).max(20.).max((width - MAX_PAGE_WIDTH) / 2.)
}

/// Headings' typeface; the theme's Monaspace Argon sets everything else.
pub(super) const HEADING_FONT: &str = "Monaspace Radon";
/// The Space Map's typeface.
pub(super) const MAP_FONT: &str = "Monaspace Krypton";
/// File paths' typeface, so they read as code.
pub(super) const PATH_FONT: &str = "Monaspace Neon";

/// A page title: 20 px semibold.
pub(super) fn title(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(HEADING_FONT)
        .text_xl()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color(INK))
        .child(text.into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Variant {
    /// White with a hairline border.
    Ghost,
    /// Black with white text, for the confirming action.
    Primary,
    /// White inside the rainbow ring, for Clinical's main actions.
    Rainbow,
    /// No border or fill until hovered.
    Quiet,
    /// Warm red with white text, for the action that moves files to the Trash.
    Danger,
}

/// A text button. Chain `.on_click` when `enabled`; a disabled button fades and ignores
/// the pointer. `compact` is the 13 px size used inside cards and toolbars.
pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: Variant,
    enabled: bool,
    compact: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(CONTROL_RADIUS))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .map(|button| {
            if compact {
                button.px(px(12.)).py(px(6.)).text_sm()
            } else {
                button.px(px(12.)).py(px(8.))
            }
        })
        .map(|button| match variant {
            Variant::Ghost => button
                .bg(color(WHITE))
                .border_1()
                .border_color(color(BORDER))
                .text_color(color(INK)),
            Variant::Rainbow => button.bg(color(WHITE)).text_color(color(INK)),
            Variant::Primary => button.bg(color(INK)).text_color(color(WHITE)),
            Variant::Quiet => button.text_color(color(MUTED)),
            Variant::Danger => button.bg(color(DANGER)).text_color(color(WHITE)),
        })
        .when(!label.is_empty(), |button| button.child(label));
    if !enabled {
        return base.opacity(0.45);
    }
    base.cursor_pointer().hover(move |button| match variant {
        Variant::Primary => button.bg(rgb(0x27272a)),
        Variant::Quiet => button.text_color(color(INK)).bg(color(SUBTLE)),
        Variant::Danger => button.bg(color(DANGER_HOVER)),
        _ => button.bg(color(SUBTLE)),
    })
}

/// A compact ghost button with a leading icon.
pub(super) fn icon_label_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    button(id, "", Variant::Ghost, enabled, true)
        .child(Icon::new(icon).small())
        .child(label)
}

/// A 32 px square icon button. Give it a tooltip naming its action.
pub(super) fn icon_button(id: impl Into<ElementId>, icon: IconName) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(32.))
        .flex_none()
        .rounded(px(9.))
        .border_1()
        .border_color(color(BORDER))
        .bg(color(WHITE))
        .text_color(color(MUTED))
        .cursor_pointer()
        .hover(|button| button.text_color(color(INK)))
        .child(Icon::new(icon).small())
}

/// A borderless icon button for rows, such as remove or Move to Trash.
pub(super) fn row_icon_button(id: impl Into<ElementId>, icon: IconName) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .flex_none()
        .rounded(px(8.))
        .text_color(color(MUTED))
        .cursor_pointer()
        .hover(|button| button.text_color(color(INK)).bg(color(TRACK)))
        .child(Icon::new(icon).small())
}

/// Wraps `inner` in Clinical's 1.5 px rainbow ring.
pub(super) fn rainbow_ring(radius: f32, inner: impl IntoElement) -> Div {
    div()
        .relative()
        .flex_none()
        .p(px(1.5))
        .rounded(px(radius))
        .child(div().absolute().inset_0().child(rainbow_fill(radius)))
        .child(ring_centre(radius))
        .child(div().relative().child(inner))
}

/// The ring's white centre, inset exactly 1.5 px from its edge so the band stays even all
/// the way round, whatever size the content settles at.
fn ring_centre(radius: f32) -> Div {
    div()
        .absolute()
        .top(px(1.5))
        .bottom(px(1.5))
        .left(px(1.5))
        .right(px(1.5))
        .rounded(px(radius - 1.5))
        .bg(color(WHITE))
}

/// A rainbow-ringed button for the main action on a screen.
pub(super) fn rainbow_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    compact: bool,
) -> Stateful<Div> {
    button(id, label, Variant::Rainbow, enabled, compact)
}

/// A horizontal rainbow that fills its box. GPUI gradients take two stops, so it is drawn
/// as one segment per neighbouring pair, with the ends rounded to `radius`.
pub(super) fn rainbow_fill(radius: f32) -> Div {
    let last = RAINBOW.len() - 2;
    div()
        .flex()
        .size_full()
        .children(RAINBOW.windows(2).enumerate().map(move |(index, pair)| {
            div()
                .flex_1()
                .h_full()
                .when(index == 0, |segment| segment.rounded_l(px(radius)))
                .when(index == last, |segment| segment.rounded_r(px(radius)))
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(rgb(pair[0]), 0.),
                    linear_color_stop(rgb(pair[1]), 1.),
                ))
        }))
}

/// How long the pointer rests before a tooltip shows; GPUI's default is 500 ms.
const TOOLTIP_DELAY: Duration = Duration::from_millis(180);

/// How long the rainbow takes to flow once, as on the Space Map's search matches.
pub(super) const RAINBOW_FLOW_SECONDS: f32 = 2.4;

/// The rainbow as a loop: `t` wraps every 1.0, blending neighbouring colours, so a moving
/// `t` makes the colours flow.
pub(super) fn rainbow_at(t: f32) -> Hsla {
    let count = RAINBOW.len();
    let position = t.rem_euclid(1.0) * count as f32;
    let from = rgb(RAINBOW[position as usize % count]);
    let to = rgb(RAINBOW[(position as usize + 1) % count]);
    let blend = position.fract();
    gpui_kit::Rgba {
        r: from.r + (to.r - from.r) * blend,
        g: from.g + (to.g - from.g) * blend,
        b: from.b + (to.b - from.b) * blend,
        a: 1.0,
    }
    .into()
}

/// A thin meter filled to `fraction` with the rainbow, such as a file's share of the scan.
pub(super) fn rainbow_meter(fraction: f32, height: f32) -> Div {
    div()
        .flex_1()
        .min_w(px(40.))
        .h(px(height))
        .rounded_full()
        .bg(color(ROW_LINE))
        .child(
            div()
                .h_full()
                // Small shares still show a sliver, so the bar reads as a bar.
                .w(gpui_kit::relative(fraction.clamp(0.02, 1.0)))
                .child(rainbow_fill(height / 2.)),
        )
}

/// The segmented control's track; fill it with `segment`s.
pub(super) fn segments() -> Div {
    div()
        .flex()
        .flex_none()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(CONTROL_RADIUS))
        .bg(color(TRACK))
}

pub(super) fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(14.))
        .py(px(6.))
        .rounded(px(8.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .map(|segment| {
            if on {
                segment.bg(color(WHITE)).text_color(color(INK)).shadow(vec![
                    BoxShadow {
                        color: hsla(240. / 360., 0.05, 0.04, 0.08),
                        offset: point(px(0.), px(1.)),
                        blur_radius: px(2.),
                        spread_radius: px(0.),
                        inset: false,
                    },
                    BoxShadow {
                        color: color(BORDER),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(0.),
                        spread_radius: px(1.),
                        inset: false,
                    },
                ])
            } else {
                segment
                    .text_color(color(MUTED))
                    .hover(|segment| segment.text_color(color(INK)))
            }
        })
        .child(label.into())
}

/// A small black pill with a figure, such as the reclaimable size on the Clean up tab.
pub(super) fn badge(text: impl Into<SharedString>) -> Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded_full()
        .bg(color(INK))
        .text_color(color(WHITE))
        .text_size(px(11.))
        .child(text.into())
}

/// A filter chip; selected chips are black.
pub(super) fn chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    count: Option<String>,
    on: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .px(px(9.))
        .py(px(2.))
        .rounded_full()
        .border_1()
        .text_size(px(11.))
        .cursor_pointer()
        .map(|chip| {
            if on {
                chip.bg(color(INK))
                    .border_color(color(INK))
                    .text_color(color(WHITE))
            } else {
                chip.bg(color(WHITE))
                    .border_color(color(BORDER))
                    .text_color(color(TEXT))
                    .hover(|chip| chip.bg(color(SUBTLE)))
            }
        })
        .child(label.into())
        .children(count.map(|count| div().opacity(0.6).child(count)))
}

/// A 36 × 20 on/off switch.
pub(super) fn switch(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .w(px(36.))
        .h(px(20.))
        .p(px(2.))
        .rounded_full()
        .cursor_pointer()
        .bg(color(if on { INK } else { 0xe4e4e7 }))
        .when(on, |track| track.justify_end())
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .bg(color(WHITE))
                .shadow_sm(),
        )
}

/// A 20 px rounded checkbox.
pub(super) fn checkbox(id: impl Into<ElementId>, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded(px(6.))
        .border(px(1.5))
        .cursor_pointer()
        .map(|check| {
            if on {
                check
                    .bg(color(INK))
                    .border_color(color(INK))
                    .text_color(color(WHITE))
                    .child(Icon::new(IconName::Check).xsmall())
            } else {
                check.bg(color(WHITE)).border_color(color(CONTROL_BORDER))
            }
        })
}

/// A grey cell with a caption over a value, as in the details panel.
pub(super) fn stat(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(CONTROL_RADIUS))
        .bg(color(SURFACE))
        .child(caption(label))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(INK))
                .text_ellipsis()
                .child(value.into()),
        )
}

/// How safe a finding is to remove. Colours differ in lightness, not hue alone.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Safe,
    Rebuilds,
    Check,
    Danger,
    Neutral,
}

impl Tone {
    /// Chip background, chip text and dot colours.
    pub(super) fn colors(self) -> (u32, u32, u32) {
        match self {
            Self::Safe => (0xecfdf3, 0x067647, 0x22c55e),
            Self::Rebuilds => (0xeff4ff, 0x1d4ed8, 0x6e8bff),
            Self::Check => (0xfff6e5, 0xb54708, 0xf59e0b),
            Self::Danger => (0xfef3f2, 0xb42318, 0xf04438),
            Self::Neutral => (TRACK, MUTED, FAINT),
        }
    }
}

pub(super) fn tone_chip(text: impl Into<SharedString>, tone: Tone) -> Div {
    let (background, foreground, _) = tone.colors();
    div()
        .flex_none()
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(color(background))
        .text_color(color(foreground))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

pub(super) fn dot(tone: Tone) -> Div {
    div()
        .size(px(8.))
        .flex_none()
        .rounded_full()
        .bg(color(tone.colors().2))
}

/// A small ⓘ that explains something on hover, so the screen itself stays short.
pub(super) fn info_hint(id: impl Into<ElementId>, text: impl Into<SharedString>) -> AnyElement {
    with_tooltip(
        div()
            .id(id)
            .flex_none()
            .text_color(color(FAINT))
            .child(Icon::new(IconName::Info).xsmall()),
        text,
    )
    .into_any_element()
}

/// Adds a hover tooltip to any stateful element.
/// Long tooltips wrap at this width instead of running across the window. GPUI lays a
/// tooltip out at its natural width, so a long one gets a fixed width to wrap within.
const TOOLTIP_WIDTH: f32 = 320.;
/// Characters that fit on one line at `TOOLTIP_WIDTH` in the tooltip's small type.
const TOOLTIP_LINE_CHARS: usize = 40;

pub(super) fn with_tooltip(element: Stateful<Div>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text: SharedString = text.into();
    element
        .tooltip(move |window, cx| {
            let text = text.clone();
            Tooltip::element(move |_, _| {
                let tip = div().py(px(2.)).child(text.clone());
                if text.chars().count() > TOOLTIP_LINE_CHARS {
                    tip.w(px(TOOLTIP_WIDTH))
                } else {
                    tip
                }
            })
            .build(window, cx)
        })
        .tooltip_show_delay(TOOLTIP_DELAY)
}

/// The search field: a magnifier, the borderless input and a ⌘K hint.
pub(super) fn search_box(input: &Entity<InputState>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px(px(12.))
        .py(px(3.))
        .text_color(color(MUTED))
        .child(Icon::new(IconName::Search).small())
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(Input::new(input).appearance(false).small().cleanable(true)),
        )
        .child(
            div()
                .flex_none()
                .px(px(8.))
                .py(px(1.))
                .rounded(px(PILL))
                .bg(color(WARM_SUBTLE))
                .text_color(color(FAINT))
                .text_size(px(11.))
                .child(if cfg!(target_os = "macos") {
                    "⌘K"
                } else {
                    "Ctrl K"
                }),
        )
}

/// A dimmed backdrop with a centred dialog card: title and close button, `body`, and an
/// optional right-aligned `footer`.
pub(super) fn modal(
    id: &'static str,
    dialog_title: impl Into<SharedString>,
    width: f32,
    body: impl IntoElement,
    footer: Option<AnyElement>,
    close: Stateful<Div>,
) -> AnyElement {
    div()
        .id((id, 0usize))
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .items_start()
        .pt(px(72.))
        .px_5()
        .bg(rgba(0x0a0a0b2e))
        .occlude()
        .child(enter(
            (id, 2usize),
            12.,
            div()
                .flex()
                .flex_col()
                .w(px(width))
                .max_w(gpui_kit::relative(0.94))
                .max_h(gpui_kit::relative(0.86))
                .rounded(px(16.))
                .border_1()
                .border_color(color(BORDER))
                .bg(color(WHITE))
                .text_color(color(INK))
                .shadow_lg()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .px_5()
                        .py_4()
                        .border_b_1()
                        .border_color(color(BORDER))
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(dialog_title.into()),
                        )
                        .child(close),
                )
                .child(
                    div()
                        .id((id, 1usize))
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .px_5()
                        .py_4()
                        .child(body),
                )
                .children(footer.map(|footer| {
                    div()
                        .flex()
                        .flex_none()
                        .justify_end()
                        .gap_2()
                        .px_5()
                        .py_3()
                        .border_t_1()
                        .border_color(color(BORDER))
                        .child(footer)
                })),
        ))
        .into_any_element()
}

/// The × button in a dialog's title row.
pub(super) fn close_button(id: impl Into<ElementId>) -> Stateful<Div> {
    row_icon_button(id, IconName::Close)
}

/// A thin hairline between sections.
pub(super) fn divider() -> Div {
    div().h(px(1.)).w_full().flex_none().bg(color(BORDER))
}

/// A small "Claude" chip on an item Claude suggested; its tooltip gives the reason.
pub(super) fn claude_chip(id: impl Into<ElementId>, reason: &str) -> Stateful<Div> {
    with_tooltip(
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.))
            .px(px(6.))
            .py(px(1.))
            .rounded_full()
            .bg(color(SELECTED))
            .text_color(color(ACCENT_TEXT))
            .text_size(px(10.))
            .font_weight(FontWeight::MEDIUM)
            .child(Icon::new(IconName::Sparkles).xsmall())
            .child("Claude"),
        format!("Suggested by Claude: {reason}"),
    )
}

#[cfg(test)]
mod tests {
    use super::tarot;

    #[test]
    fn tarot_card_arrives_back_up_turns_edge_on_then_face_up() {
        // Starts a full shift away, back up, at full width.
        assert_eq!(tarot(0.), (1., 1., true));
        // Arrived, then turning: narrower, back still up.
        let (away, width, back) = tarot(0.6);
        assert!(away == 0. && width < 1. && back);
        // Edge-on at the turn, then the face shows and widens to full.
        assert!(tarot(0.72).1 < 0.01);
        let (_, width, back) = tarot(0.85);
        assert!(width > 0. && width < 1. && !back);
        let (away, width, back) = tarot(1.);
        assert!(away == 0. && (width - 1.).abs() < 1e-6 && !back);
    }
}
