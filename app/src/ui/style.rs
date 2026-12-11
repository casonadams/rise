use nsh_core::prelude::*;

pub(crate) const BG_PAGE: u32 = 0x0f172a;
pub(crate) const BG_PANEL: u32 = 0x1e293b;
pub(crate) const BG_ACCENT: u32 = 0x2563eb;
pub(crate) const BG_SECONDARY: u32 = 0x334155;
pub(crate) const TEXT_MAIN: u32 = 0xf8fafc;
pub(crate) const TEXT_MUTED: u32 = 0x94a3b8;
pub(crate) const TEXT_GOLD: u32 = 0xfbbf24;

pub(crate) fn button(
    label: impl Into<String>,
    accent: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let surface =
        view()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(if accent { BG_ACCENT } else { BG_SECONDARY }));
    pressable(surface, text(label.into()), TEXT_MAIN, on_press)
}

pub(super) fn pressable(
    surface: View,
    label: Text,
    foreground: u32,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    surface
        .active(|s| s.opacity(0.75))
        .on_press(on_press)
        .child(
            label
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(foreground)),
        )
}

pub(crate) fn stat_pill(
    label: &'static str,
    value: impl Fn() -> String + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .rounded_xs()
        .bg(rgb(BG_PAGE))
        .child(text(label).text_xs().text_color(rgb(TEXT_MUTED)))
        .child(
            text(value)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT_GOLD)),
        )
}
