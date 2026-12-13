use super::{MapNumber, Menu, roster::Table, wide};
use crate::{
    skirmish::{SoloSetup, victory_hint},
    ui::style::{
        BG_PAGE, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button, caption,
    },
};
use nsh_core::{element::ImageSrc, prelude::*};
use rise_core::sim::Landscape;

pub(super) fn map(menu: Menu, field: Signal<String>, table: Table) -> View {
    land(menu.setup, Some(table))
        .child(number_field(menu, field))
        .child(rules(menu.setup))
}

pub(super) fn land(setup: Signal<SoloSetup>, table: Option<Table>) -> View {
    let mut panel = view().gap_2().items_center();
    if wide() {
        panel = panel.w(|| px((window().width.0 * 0.39).min(380.)));
    }
    let mut panel = panel.child(chart(setup, table));
    if let Some(roster) = table {
        panel = panel.child(roster.location());
    }
    panel
        .child(
            text(move || setup.get().settings.landscape.label())
                .font_family(SERIF)
                .text_size(px(22.))
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            text(move || terrain(setup.get().settings.landscape))
                .text_center()
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        )
}

fn chart(setup: Signal<SoloSetup>, table: Option<Table>) -> impl IntoElement {
    dynamic(move || {
        let side = (window().width.0 - 56.).min(if wide() {
            (window().height.0 * 0.40).clamp(224., 316.)
        } else {
            274.
        });
        let span = side - 10.;
        let plan = setup.get();
        let Some(map) = plan.map else {
            return view();
        };
        let scene = match table {
            Some(_) => plan.start(map.seed(), ""),
            None => plan.free_play(map).start(""),
        };
        let drawing = ImageSrc::svg_markup(&rise_render::opening_svg(&scene));
        let mut board = view()
            .w(px(span))
            .h(px(span))
            .child(svg(drawing).absolute().inset_0().w_full().h_full());
        if let Some(roster) = table {
            for pin in rise_render::OpeningPin::seats(&scene) {
                if let Some(seat) = plan.seats().find(|s| s.id() == pin.owner) {
                    board = board.child(roster.pin(seat, pin.center(span), span));
                }
            }
        }
        view()
            .w(px(side))
            .h(px(side))
            .border_1()
            .border_color(rgb(TEXT_GOLD))
            .p_1()
            .bg(rgb(BG_PAGE))
            .child(board)
    })
}

fn terrain(landscape: Landscape) -> &'static str {
    match landscape {
        Landscape::Heartland => "Open plains. Settle early to claim the center.",
        Landscape::Woodlands => "Dense woods support a thriving timber industry.",
        Landscape::Highlands => "Build mines on hills for a lower timber cost.",
        Landscape::Riverlands => "Guard the crossings and fish from your harbors.",
        Landscape::Archipelago => "Protect the sea lanes. Land units ferry across open water.",
    }
}

pub(super) fn number_field(menu: Menu, field: Signal<String>) -> View {
    view()
        .w_full()
        .gap_1()
        .child(caption("MAP NUMBER"))
        .child(
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .child(
                    view().flex_1().child(
                        nsh_base::input()
                            .keyboard_type(KeyboardType::Number)
                            .select_text_on_focus(true)
                            .max_length(MapNumber::DIGITS as u32)
                            .h(px(44.))
                            .w_full()
                            .px_3()
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(EDGE))
                            .bg(rgb(BG_PAGE))
                            .text_color(rgb(TEXT_MAIN))
                            .value(move || field.get())
                            .placeholder("000000")
                            .on_change(move |v: &str| {
                                field.set(v.to_owned());
                                menu.ctrl.notice.set(None);
                                if let Some(number) = MapNumber::read(v) {
                                    menu.setup.update(|s| s.map = Some(number));
                                }
                            }),
                    ),
                )
                .child(button(
                    "New map",
                    Emphasis::Secondary,
                    move || match MapNumber::roll() {
                        Err(e) => menu.ctrl.notice.set(Some(e.to_string())),
                        Ok(number) => {
                            menu.ctrl.notice.set(None);
                            field.set(number.label());
                            menu.setup.update(|s| s.map = Some(number));
                        }
                    },
                )),
        )
        .child(when(
            move || MapNumber::read(&field.get()).is_none(),
            || {
                text("Enter one to six digits.")
                    .text_sm()
                    .text_color(rgb(TEXT_GOLD))
            },
        ))
}

fn rules(s: Signal<SoloSetup>) -> View {
    view()
        .w_full()
        .gap_1()
        .pt_2()
        .border_t_1()
        .border_color(rgb(EDGE))
        .child(
            text(move || victory_hint(s.get().settings.victory))
                .text_sm()
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            text(move || match s.get().difficulty.opening_seconds() {
                0 => "Rivals can attack from the outset.".to_owned(),
                t => format!("Rivals wait {} minutes before launching attacks.", t / 60),
            })
            .text_sm()
            .text_color(rgb(TEXT_MUTED)),
        )
}
