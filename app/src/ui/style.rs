use nsh_core::prelude::*;

pub(crate) const BG_PAGE: u32 = 0x071a1f;
pub(crate) const BG_PANEL: u32 = 0x0e282d;
pub(crate) const BG_ACCENT: u32 = 0xe5bf79;
pub(crate) const BG_SECONDARY: u32 = 0x17383d;
pub(crate) const EDGE: u32 = 0x406065;
pub(crate) const TEXT_MAIN: u32 = 0xfcf5df;
pub(crate) const TEXT_MUTED: u32 = 0xb2c8c4;
pub(crate) const TEXT_GOLD: u32 = 0xf1d193;
pub(super) const SERIF: &str = "Georgia";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Emphasis {
    Primary,
    Secondary,
}

pub(super) fn harbor() -> View {
    view()
        .flex_1()
        .child(native("rise.harbor").key("harbor").absolute().inset_0())
}

pub(super) fn sprite(icon: rise_render::art::Sprite, side: f32) -> impl IntoElement {
    native("rise.sprite")
        .key("sprite")
        .w(px(side))
        .h(px(side))
        .prop(
            "source",
            nsh_core::JsonValue::String(format!("{}#{}", icon.sheet.path(), icon.cell)),
        )
}

pub(super) fn caption(label: &'static str) -> Text {
    text(label)
        .text_size(px(11.))
        .letter_spacing(px(1.6))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(TEXT_GOLD))
}

pub(super) fn button(
    label: impl Into<String>,
    emphasis: Emphasis,
    on_press: impl Fn() + 'static,
) -> View {
    let (base, edge, hover, ink) = match emphasis {
        Emphasis::Primary => (BG_ACCENT, TEXT_GOLD, 0xf9d898, BG_PAGE),
        Emphasis::Secondary => (BG_SECONDARY, EDGE, 0x24484c, TEXT_MAIN),
    };
    view()
        .flex_1()
        .h(px(44.))
        .border_1()
        .border_color(rgb(edge))
        .rounded_sm()
        .items_center()
        .justify_center()
        .bg(rgb(base))
        .cursor_pointer()
        .hover(move |s| s.bg(rgb(hover)).border_color(rgb(TEXT_GOLD)))
        .active(|s| s.opacity(0.8))
        .on_press(on_press)
        .child(
            text(label.into())
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ink)),
        )
}

pub(super) fn pressable(
    surface: View,
    label: Text,
    foreground: u32,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    surface
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(TEXT_GOLD)))
        .active(|s| s.opacity(0.75))
        .on_press(on_press)
        .child(
            label
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(foreground)),
        )
}

pub(super) fn accent(id: rise_core::FactionId) -> u32 {
    let color = rise_render::faction_rgb(id);
    u32::from_be_bytes([0, color.r, color.g, color.b])
}
