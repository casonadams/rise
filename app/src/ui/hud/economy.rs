use super::{HUD_CAPPED, income_label, menu};
use crate::game::{Action, Control, Controller, Panel};
use crate::ui::style::{BG_PAGE, BG_PANEL, EDGE, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, sprite};
use nsh_core::prelude::*;
use rise_core::{ResourceKind, WONDER_VICTORY_POINTS};
use rise_render::art::Sprite;

pub(super) fn top_bar(ctrl: Controller) -> impl IntoElement {
    view()
        .bg(rgb(BG_PAGE))
        .border_b_1()
        .border_color(rgb(0x9b8050))
        .child(native("rise.panel").absolute().inset_0())
        .child(dynamic(move || {
            let wide = window().width.0 >= 1190. || (short_screen() && window().width.0 >= 735.);
            let mut row = view().items_center().gap_2().px_3().py_2();
            if wide {
                row = row.flex_row();
            }
            if short_screen() {
                row = row.py_1().gap_1();
            }
            row.child(resources(ctrl, wide)).child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(summary(ctrl))
                    .child(when(
                        || {
                            window().width.0 >= 470.
                                && (!short_screen() || window().width.0 >= 1020.)
                        },
                        move || age(ctrl),
                    ))
                    .child(menu::controls(ctrl)),
            )
        }))
}

fn short_screen() -> bool {
    window().height.0 < 540.
}

fn resources(ctrl: Controller, wide: bool) -> impl IntoElement {
    let mut row = view().flex_row().items_center();
    if wide {
        row = row.flex_1();
    } else {
        row = row.w_full();
    }
    for kind in ResourceKind::ALL {
        row = row.child(resource(ctrl, kind));
    }
    row
}

pub(super) fn open(ctrl: Controller, kind: ResourceKind) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Economy(kind))));
}

fn resource(ctrl: Controller, kind: ResourceKind) -> impl IntoElement {
    let mut badge = view()
        .flex_1()
        .items_center()
        .gap_1()
        .border_r_1()
        .border_color(rgb(EDGE));
    let small = short_screen() && window().width.0 < 620.;
    if small || window().width.0 >= 730. {
        badge = badge.flex_row().justify_center();
    }
    let icon = if small {
        16.
    } else if window().width.0 < 730. || short_screen() {
        21.
    } else {
        32.
    };
    badge
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x194247)))
        .on_press(move || open(ctrl, kind))
        .child(sprite(Sprite::resource(kind), icon))
        .child(when(
            move || !short_screen() && ctrl.hud.with(|h| h.income[kind as usize].limit.is_some()),
            move || income_meter(ctrl, kind),
        ))
        .child(
            view()
                .gap_0()
                .child(
                    view()
                        .flex_row()
                        .gap_1()
                        .items_center()
                        .child(stockpile(ctrl, kind))
                        .child(when(
                            || window().width.0 > 1390.,
                            move || {
                                text(kind.label())
                                    .text_size(px(11.))
                                    .text_color(rgb(TEXT_MUTED))
                            },
                        )),
                )
                .child(when(move || !small, move || resource_rate(ctrl, kind))),
        )
        .tooltip(view().p_2().bg(rgb(BG_PANEL)).child(
            text(format!("{}  ·  Manage economy  B", kind.label())).text_color(rgb(TEXT_MAIN)),
        ))
}

fn stockpile(ctrl: Controller, kind: ResourceKind) -> Text {
    text(move || {
        ctrl.hud
            .with(|h| stock(h.resources.amount(kind), window().width.0))
    })
    .font_weight(FontWeight::BOLD)
    .text_size(|| {
        let width = window().width.0;
        if short_screen() && width < 620. {
            px(12.)
        } else if width < 390. || short_screen() {
            px(14.)
        } else {
            px(17.)
        }
    })
    .text_color(rgb(TEXT_MAIN))
}

fn stock(amount: i32, width: f32) -> String {
    let threshold = if width < 1000. { 10_000 } else { 1_000_000 };
    if amount < threshold {
        return amount.to_string();
    }
    let (divisor, suffix) = if amount >= 1_000_000_000 {
        (1_000_000_000, "B")
    } else if amount >= 1_000_000 {
        (1_000_000, "M")
    } else {
        (1_000, "k")
    };
    let whole = amount / divisor;
    let tenth = amount % divisor / (divisor / 10);
    if whole >= 100 || tenth == 0 {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}.{tenth}{suffix}")
    }
}

fn income_meter(ctrl: Controller, kind: ResourceKind) -> View {
    super::meter(move || {
        ctrl.hud.with(|hud| {
            let income = hud.income[kind as usize];
            let color = if income.capped { HUD_CAPPED } else { 0x78c7a2 };
            (income.earned, income.limit.unwrap_or_default(), color)
        })
    })
    .absolute()
    .left(px(10.))
    .right(px(10.))
    .bottom(px(-5.))
}

fn resource_rate(ctrl: Controller, kind: ResourceKind) -> Text {
    text(move || ctrl.hud.with(|h| rate(h.income[kind as usize])))
        .text_size(|| {
            px(if window().width.0 < 720. || short_screen() {
                9.
            } else {
                11.
            })
        })
        .text_color(move || {
            ctrl.hud.with(|h| {
                rgb(if h.income[kind as usize].capped {
                    HUD_CAPPED
                } else {
                    0x96dcb9
                })
            })
        })
}

fn rate(reading: rise_core::sim::IncomeReading) -> String {
    if window().width.0 < 620. || short_screen() {
        if reading.limit.is_none() {
            return format!("+{}", reading.earned);
        }
        if reading.capped {
            return format!("+{} CAP", reading.earned);
        }
    }
    income_label(reading)
}

fn summary(ctrl: Controller) -> impl IntoElement {
    view()
        .gap_1()
        .child(
            view()
                .flex_row()
                .gap_1()
                .items_center()
                .child(sprite(Sprite::POPULATION, 18.))
                .child(
                    text(move || ctrl.hud.with(|h| format!("{}/{}", h.pop_used, h.pop_cap)))
                        .text_xs()
                        .text_color(rgb(TEXT_MAIN)),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap_1()
                .items_center()
                .cursor_pointer()
                .hover(|v| v.bg(rgb(BG_PANEL)))
                .on_press(move || super::wonders::open(ctrl))
                .child(sprite(Sprite::MONUMENT, 18.))
                .child(
                    text(move || {
                        ctrl.hud.with(|h| {
                            if let Some(bid) = h.catalog.wonders.ours() {
                                format!("{}%", bid.percent)
                            } else if h.standings.offers_goal(rise_core::sim::Victory::Wonders) {
                                format!("{}/{WONDER_VICTORY_POINTS}", h.wonder_points)
                            } else {
                                format!("{} pts", h.wonder_points)
                            }
                        })
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_GOLD)),
                ),
        )
}

fn age(ctrl: Controller) -> impl IntoElement {
    view()
        .cursor_pointer()
        .hover(|v| v.bg(rgb(BG_PANEL)))
        .on_press(move || super::research::open(ctrl))
        .gap_1()
        .items_center()
        .child(
            text(move || {
                let age = ctrl.hud.with(|h| h.age.label());
                match ctrl.room_code.get() {
                    Some(code) => format!("{code}  ·  {age}"),
                    None => age.into(),
                }
            })
            .font_family(SERIF)
            .text_size(px(17.))
            .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            text(format!(
                "Income / {}s game time",
                rise_core::sim::INCOME_SECONDS
            ))
            .text_size(px(11.))
            .text_color(rgb(TEXT_MUTED)),
        )
}

#[cfg(test)]
mod tests {
    use super::stock;

    #[test]
    fn stockpile_rounding_never_claims_an_unearned_resource() {
        for (amount, width, expected) in [
            (9_999, 320., "9999"),
            (10_000, 390., "10k"),
            (10_999, 390., "10.9k"),
            (10_999, 1440., "10999"),
            (999_999, 844., "999k"),
            (1_001_000, 390., "1M"),
            (i32::MAX, 390., "2.1B"),
        ] {
            assert_eq!(stock(amount, width), expected);
        }
    }
}
