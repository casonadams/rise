use crate::{
    skirmish::{Seat, SoloSetup},
    ui::style::{
        BG_PANEL, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, accent,
        button, caption, sprite,
    },
};
use nsh_core::prelude::*;
use rise_core::Nation;
use rise_render::art::Sprite;

impl Seat {
    fn role(self, setup: SoloSetup) -> &'static str {
        if self == setup.player() {
            "You"
        } else if setup.settings.teams.allied(setup.player().id(), self.id()) {
            "Ally"
        } else {
            "Rival"
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Table {
    setup: Signal<SoloSetup>,
    chosen: Signal<Seat>,
}

impl Table {
    pub(super) fn new(setup: Signal<SoloSetup>) -> Self {
        Self {
            setup,
            chosen: signal(setup.get_untracked().player()),
        }
    }

    pub(super) fn pin(self, seat: Seat, (x, y): (f32, f32), span: f32) -> View {
        let d = span / 11. + 8.;
        let target = d.max(40.);
        let selected = move || self.chosen.get() == seat;
        let home = move || self.setup.get().player() == seat;
        view()
            .absolute()
            .left(px(x - target * 0.5))
            .top(px(y - target * 0.5))
            .w(px(target))
            .h(px(target))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_press(move || self.chosen.set(seat))
            .child(
                view()
                    .w(px(d))
                    .h(px(d))
                    .rounded_full()
                    .border_2()
                    .border_color(move || rgba(if selected() { 0xffd96eff } else { 0x00000000 }))
                    .hover(|s| s.border_color(rgb(0xfff3d1)))
                    .child(when(home, move || {
                        view()
                            .absolute()
                            .top(px(-7.))
                            .left(px(d * 0.5 - 6.5))
                            .w(px(9.))
                            .h(px(9.))
                            .rounded_full()
                            .bg(rgb(TEXT_GOLD))
                            .border_1()
                            .border_color(rgb(0x172628))
                    })),
            )
    }

    pub(super) fn location(self) -> impl IntoElement {
        dynamic(move || {
            let plan = self.setup.get();
            let seat = self.chosen.get();
            let number = seat.id().seat_number();
            let line = view().h(px(38.)).w_full().flex_row().items_center();
            if seat == plan.player() {
                line.justify_center().child(
                    text(format!("Start {number}  ·  Select a number to move"))
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                )
            } else {
                let name = plan.nation_for(seat).spec().name;
                line.gap_2()
                    .child(sprite(Sprite::emblem(plan.nation_for(seat)), 29.))
                    .child(
                        text(format!("{number}  ·  {name}"))
                            .text_sm()
                            .text_color(rgb(TEXT_GOLD)),
                    )
                    .child(view().flex_1())
                    .child(self.move_here())
            }
        })
    }

    fn move_here(self) -> View {
        view().w(px(105.)).flex_row().child(
            button("Start here", Emphasis::Primary, move || {
                let mut plan = self.setup.get_untracked();
                plan.take_seat(self.chosen.get_untracked());
                self.replace(plan);
            })
            .h(px(38.)),
        )
    }

    pub(super) fn resize(self) {
        let mut settings = self.setup.get_untracked();
        settings.cycle_size();
        self.replace(settings);
    }

    pub(super) fn replace(self, plan: SoloSetup) {
        self.chosen.set(plan.player());
        self.setup.set(plan);
    }

    fn select(self, nation: Nation) {
        self.setup
            .update(|s| s.assign(self.chosen.get_untracked(), nation));
    }

    fn current(self) -> Nation {
        self.setup.get().nation_for(self.chosen.get())
    }

    pub(super) fn picker(self) -> View {
        let mut row = view().flex_row().gap_1();
        for nation in Nation::ALL {
            row = row.child(self.emblem(nation));
        }
        view()
            .gap_1()
            .child(row)
            .child(when(
                move || !super::wide() && self.setup.get().player() != self.chosen.get(),
                move || self.move_here(),
            ))
            .child(
                text(move || {
                    let seat = self.chosen.get();
                    let specs = self.current().spec();
                    let role = seat.role(self.setup.get());
                    format!(
                        "{}  ·  {}  ·  {}",
                        seat.id().seat_number(),
                        role,
                        specs.name
                    )
                })
                .font_family(SERIF)
                .text_size(px(20.))
                .text_color(rgb(TEXT_GOLD)),
            )
            .child(
                text(move || self.current().spec().summary)
                    .text_sm()
                    .text_color(rgb(TEXT_MAIN)),
            )
    }

    fn emblem(self, nation: Nation) -> View {
        let chosen = move || self.current() == nation;
        view()
            .flex_1()
            .py_1()
            .items_center()
            .justify_center()
            .rounded_sm()
            .border_1()
            .border_color(move || rgb(if chosen() { TEXT_GOLD } else { EDGE }))
            .bg(move || rgb(if chosen() { BG_SECONDARY } else { BG_PANEL }))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(TEXT_GOLD)))
            .on_press(move || self.select(nation))
            .child(dynamic(move || {
                sprite(
                    Sprite::emblem(nation),
                    (window().width.0 / 9. - 6.).clamp(24., 51.),
                )
            }))
            .child(when(
                || window().width.0 >= 480.,
                move || {
                    text(nation.spec().name)
                        .text_size(px(12.))
                        .text_color(rgb(TEXT_MAIN))
                },
            ))
    }

    pub(super) fn list(self) -> View {
        view()
            .gap_1()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(caption("SELECT A SEAT"))
                    .child(
                        view()
                            .py_1()
                            .cursor_pointer()
                            .on_press(move || {
                                self.chosen.set(self.setup.get_untracked().player());
                                self.setup.update(SoloSetup::rotate);
                            })
                            .child(
                                text("Reset nations")
                                    .text_size(px(13.))
                                    .text_color(rgb(TEXT_GOLD)),
                            ),
                    ),
            )
            .child(dynamic(move || self.rows(self.setup.get())))
    }

    fn rows(self, setup: SoloSetup) -> View {
        let seats = setup.seats().collect::<Vec<_>>();
        let mut list = view().gap_1();
        for chunk in seats.chunks(2) {
            let mut row = view().flex_row().gap_1();
            for &seat in chunk {
                row = row.child(self.entry(setup, seat));
            }
            if chunk.len() == 1 {
                row = row.child(view().flex_1());
            }
            list = list.child(row);
        }
        list
    }

    fn entry(self, setup: SoloSetup, seat: Seat) -> View {
        let id = seat.id();
        let selected = move || self.chosen.get() == seat;
        let nation = setup.nation_for(seat);
        view()
            .flex_1()
            .flex_row()
            .gap_2()
            .px_2()
            .items_center()
            .h(px(40.))
            .rounded_sm()
            .border_1()
            .border_color(move || rgb(if selected() { TEXT_GOLD } else { EDGE }))
            .bg(move || rgb(if selected() { BG_SECONDARY } else { BG_PANEL }))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(TEXT_GOLD)))
            .on_press(move || self.chosen.set(seat))
            .child(
                view()
                    .w(px(21.))
                    .h(px(21.))
                    .rounded_full()
                    .items_center()
                    .justify_center()
                    .bg(rgb(accent(id)))
                    .child(
                        text(id.seat_number().to_string())
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .text_color(rgb(0x061719)),
                    ),
            )
            .child(when(
                || window().width.0 > 490.,
                move || sprite(Sprite::emblem(nation), 29.),
            ))
            .child(dynamic(move || {
                let mut line = view().flex_1();
                if window().width.0 > 490. {
                    line = line.flex_row().items_center().justify_between();
                }
                line.child(
                    text(nation.spec().name)
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                )
                .child(
                    text(seat.role(setup))
                        .text_size(px(12.))
                        .text_color(rgb(TEXT_MUTED)),
                )
            }))
    }
}
