//! The few controls Falco draws itself, on top of the component library's.
use crate::theme::{Tokens, accent, on_accent};
use gpui::{
    AnyElement, BoxShadow, Div, ElementId, FontWeight, Pixels, Rgba, Role, SharedString, Stateful,
    div, point, prelude::*, px, relative,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Icon, Sizable as _};
use gpui_kit_assets::IconNamed;

pub const SEMIBOLD: FontWeight = FontWeight(600.);
pub const BOLD: FontWeight = FontWeight(700.);

pub fn mix(a: Rgba, b: Rgba, amount: f32) -> Rgba {
    let amount = amount.clamp(0., 1.);
    let part = |a: f32, b: f32| a + (b - a) * amount;
    Rgba {
        r: part(a.r, b.r),
        g: part(a.g, b.g),
        b: part(a.b, b.b),
        a: part(a.a, b.a),
    }
}

fn ring(gap: Rgba, color: Rgba) -> Vec<BoxShadow> {
    let shadow = |color: Rgba, spread: f32| BoxShadow {
        color: color.into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: false,
    };
    vec![shadow(color, 4.), shadow(gap, 2.)]
}

/// Something that can be pressed with the mouse, Enter or Space.
pub fn pressable(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: Rgba,
    ink: Rgba,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .focus_visible(move |s| s.shadow(ring(on, ink)))
}

/// A quiet icon button whose purpose is said in a tooltip.
pub fn icon_button(id: impl Into<ElementId>, icon: impl IconNamed, label: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .icon(Icon::new(icon))
        .tooltip(label)
        .accessibility_label(label)
}

pub fn small(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).label(label).outline().small()
}

/// Text that explains the control beside it.
pub fn hint(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(14.))
        .line_height(relative(1.4))
        .text_color(t.muted)
        .child(text.into())
}

pub fn heading(text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(ElementId::Name(format!("heading-{text}").into()))
        .role(Role::Heading)
        .aria_label(text.clone())
        .text_size(px(17.))
        .line_height(px(24.))
        .font_weight(BOLD)
        .child(text)
}

pub fn rule(t: &Tokens) -> Div {
    div().h(px(1.)).w_full().flex_shrink_0().bg(t.line)
}

/// An empty list: what will be here, and how to get it here.
pub fn empty(title: impl Into<SharedString>, detail: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .py(px(40.))
        .max_w(px(460.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(20.))
                .line_height(px(28.))
                .font_weight(BOLD)
                .child(title.into()),
        )
        .child(hint(detail, t).text_size(px(15.)))
}

/// The keyboard key you hold to talk, drawn as the key itself.
pub fn keycap(label: &str, held: f32, size: Pixels) -> Div {
    let depth = px(7. - 5. * held);
    let face = mix(accent(), on_accent(), held);
    let letters = label.chars().count();
    let text = match letters {
        0..=3 => 46.,
        4..=6 => 30.,
        7..=8 => 24.,
        _ => 19.,
    };
    div().w_full().h(size).pt(px(7.) - depth).child(
        div()
            .size_full()
            .pb(depth)
            .rounded(px(14.))
            .bg(mix(face, gpui::rgb(0x000000), 0.28))
            .child(
                div()
                    .size_full()
                    .rounded(px(14.))
                    .bg(face)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(mix(on_accent(), accent(), held))
                    .text_size(px(text))
                    .font_weight(BOLD)
                    .child(label.to_owned()),
            ),
    )
}

/// Falco's mark: the barring on a peregrine's chest, short bars in staggered rows.
pub fn mark(color: Rgba) -> Div {
    let bar = |w: f32| div().w(px(w)).h(px(3.)).rounded(px(1.5)).bg(color);
    let row = |inset: f32, widths: [f32; 2]| {
        div()
            .flex()
            .gap(px(3.))
            .pl(px(inset))
            .child(bar(widths[0]))
            .child(bar(widths[1]))
    };
    div()
        .w(px(24.))
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(row(0., [9., 9.]))
        .child(row(3., [9., 9.]))
        .child(row(0., [5., 13.]))
        .child(row(3., [6., 6.]))
}

/// Text with a line break where the dictation has one.
pub fn paragraphs(text: &str) -> Div {
    div().flex().flex_col().children(
        text.split('\n')
            .map(|line| {
                div()
                    .min_h(px(8.))
                    .child(line.to_owned())
                    .into_any_element()
            })
            .collect::<Vec<AnyElement>>(),
    )
}
