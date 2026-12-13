use super::{heading, open};
use crate::game::{Controller, Options, Panel, Setting};
use crate::ui::style::{EDGE, Emphasis, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button};
use nsh_core::prelude::*;

const ROWS: &[(Setting, &str, &str)] = &[
    (
        Setting::Camera,
        "Camera speed",
        "Changes how fast WASD, arrow keys and edge scrolling move the map.",
    ),
    (
        Setting::Edge,
        "Edge scrolling",
        "Rest your mouse at a window edge to pan. Dragging and touch stay manual.",
    ),
    (
        Setting::Motion,
        "Motion",
        "Reduced keeps units moving and turns off ambient animation, flashes and hit effects.",
    ),
    (
        Setting::Bars,
        "Health bars",
        "Automatic shows damage and selected troops. Choose Always to see all visible health.",
    ),
    (
        Setting::Numbers,
        "Player numbers",
        "Match unit badges, flags and city names to numbered players on the territory map.",
    ),
];

pub(super) fn panel(ctrl: Controller) -> impl IntoElement {
    let mut panel = view()
        .key("display-options")
        .gap_3()
        .child(heading("Display & controls"))
        .child(native("rise.fullscreen").h(px(44.)).w_full());
    for &(setting, title, detail) in ROWS {
        panel = panel.child(option(ctrl, setting, title, detail));
    }
    panel
        .child(
            text(move || {
                ctrl.notice.get().unwrap_or_else(|| {
                    "Changes apply immediately and are saved on this device.".into()
                })
            })
            .text_center()
            .text_sm()
            .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button("Menu", Emphasis::Secondary, move || {
                    open(ctrl, Panel::Menu)
                }))
                .child(button("Reset", Emphasis::Secondary, move || {
                    ctrl.update_options(Options::default())
                }))
                .child(button("Back to map", Emphasis::Primary, move || {
                    open(ctrl, Panel::Battlefield)
                })),
        )
}

fn option(
    ctrl: Controller,
    setting: Setting,
    title: &'static str,
    detail: &'static str,
) -> impl IntoElement {
    view()
        .pt_3()
        .border_t_1()
        .border_color(rgb(EDGE))
        .flex_row()
        .items_center()
        .gap_3()
        .child(
            view()
                .flex_1()
                .min_w(px(0.))
                .gap_1()
                .child(
                    text(title)
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT_MAIN)),
                )
                .child(text(detail).text_sm().text_color(rgb(TEXT_MUTED))),
        )
        .child(
            view()
                .w(|| px(if window().width.0 < 500. { 100. } else { 146. }))
                .flex_row()
                .child(dynamic(move || {
                    button(
                        ctrl.options.get().value(setting),
                        Emphasis::Secondary,
                        move || ctrl.change_setting(setting),
                    )
                })),
        )
}
