use super::style::{
    BG_PANEL, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button,
    caption, sprite,
};
use crate::skirmish::SoloSetup;
use nsh_core::prelude::*;
use rise_core::Nation;
use rise_render::art::Sprite;

#[derive(Clone, Copy)]
pub(super) struct Gallery {
    pub(super) setup: Signal<SoloSetup>,
    draft: Signal<Nation>,
    open: Signal<bool>,
}

impl Gallery {
    pub(super) fn new(setup: Signal<SoloSetup>) -> Self {
        Self {
            setup,
            draft: signal(setup.get_untracked().nation),
            open: signal(false),
        }
    }

    fn choose(self) {
        self.draft.set(self.setup.get_untracked().nation);
        self.open.set(true);
    }

    fn apply(self) {
        self.setup.update(|s| s.nation = self.draft.get_untracked());
        self.open.set(false);
    }

    fn cycle(self, step: usize) {
        self.setup
            .update(|s| s.nation = Nation::by_index(s.nation as usize + step));
    }

    pub(super) fn picker(self) -> impl IntoElement {
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .py_2()
            .border_t_1()
            .border_b_1()
            .border_color(rgb(EDGE))
            .bg(rgba(0x0b2428de))
            .child(arrow("‹", move || self.cycle(Nation::ALL.len() - 1)))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.))
                    .items_center()
                    .gap_1()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(BG_SECONDARY)))
                    .on_press(move || self.choose())
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(dynamic(move || {
                                sprite(Sprite::emblem(self.setup.get().nation), 30.)
                            }))
                            .child(
                                text(move || self.setup.get().nation.spec().name)
                                    .font_family(SERIF)
                                    .text_size(px(25.))
                                    .text_color(rgb(TEXT_MAIN)),
                            )
                            .child(text("⌄").text_color(rgb(TEXT_GOLD))),
                    )
                    .child(
                        text(move || self.setup.get().nation.spec().summary)
                            .text_center()
                            .text_size(px(13.))
                            .text_color(rgb(TEXT_MUTED)),
                    ),
            )
            .child(arrow("›", move || self.cycle(1)))
    }

    pub(super) fn layer(self) -> impl IntoElement {
        when(
            move || self.open.get(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .p_2()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x021218dc))
                    .child(
                        view()
                            .max_w(px(1044.))
                            .w_full()
                            .max_h(|| px((window().height.0 - 16.).max(160.)))
                            .bg(rgb(BG_PANEL))
                            .border_1()
                            .border_color(rgb(0xac8a56))
                            .rounded_md()
                            .overflow_hidden()
                            .child(
                                scroll().min_h(px(0.)).flex_shrink(1.).child(
                                    view()
                                        .flex_shrink_0()
                                        .p_3()
                                        .gap_3()
                                        .child(heading())
                                        .child(dynamic(move || grid(self.draft)))
                                        .child(dynamic(move || profile(self.draft.get()))),
                                ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .justify_center()
                                    .p_3()
                                    .border_t_1()
                                    .border_color(rgb(EDGE))
                                    .child(
                                        view()
                                            .w_full()
                                            .max_w(px(452.))
                                            .flex_row()
                                            .gap_2()
                                            .child(button("Back", Emphasis::Secondary, move || {
                                                self.open.set(false)
                                            }))
                                            .child(button(
                                                "Choose nation",
                                                Emphasis::Primary,
                                                move || self.apply(),
                                            )),
                                    ),
                            ),
                    )
            },
        )
    }
}

fn arrow(mark: &'static str, cycle: impl Fn() + 'static) -> View {
    view()
        .px_2()
        .py_3()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BG_SECONDARY)))
        .active(|s| s.opacity(0.7))
        .on_press(cycle)
        .child(
            text(mark)
                .font_family(SERIF)
                .text_3xl()
                .text_color(rgb(TEXT_GOLD)),
        )
}

fn heading() -> View {
    view()
        .items_center()
        .gap_1()
        .child(
            text("Choose your nation")
                .font_family(SERIF)
                .text_size(|| px(if compact() { 23. } else { 31. }))
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(when(
            || !compact(),
            || {
                text("Select a nation to compare its strengths and plan your opening.")
                    .text_color(rgb(TEXT_MUTED))
                    .text_sm()
                    .text_center()
            },
        ))
}

fn compact() -> bool {
    window().width.0 < 680.
}

fn grid(draft: Signal<Nation>) -> View {
    let columns = if compact() { 2 } else { 3 };
    let mut grid = view().gap_2();
    for chunk in Nation::ALL.chunks(columns) {
        let mut row = view().flex_row().gap_2();
        for &nation in chunk {
            row = row.child(card(draft, nation));
        }
        grid = grid.child(row);
    }
    grid
}

fn canvas_height() -> f32 {
    let size = window();
    if compact() {
        (size.height.0 * 0.095).clamp(59., 100.)
    } else {
        (size.height.0 * 0.162).clamp(84., 163.)
    }
}

fn card(draft: Signal<Nation>, nation: Nation) -> View {
    let spec = nation.spec();
    view()
        .flex_1()
        .min_w(px(0.))
        .border_1()
        .rounded_sm()
        .overflow_hidden()
        .border_color(move || {
            rgb(if draft.get() == nation {
                TEXT_GOLD
            } else {
                EDGE
            })
        })
        .bg(move || {
            rgb(if draft.get() == nation {
                0x23494c
            } else {
                0x071f24
            })
        })
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BG_SECONDARY)).border_color(rgb(TEXT_GOLD)))
        .on_press(move || draft.set(nation))
        .child(painting(draft, nation))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_center()
                .gap_2()
                .p_2()
                .child(when(
                    || !compact(),
                    move || sprite(Sprite::emblem(nation), 33.),
                ))
                .child(
                    text(spec.name)
                        .font_family(SERIF)
                        .text_size(|| px(if compact() { 18. } else { 22. }))
                        .text_color(move || {
                            rgb(if draft.get() == nation {
                                TEXT_GOLD
                            } else {
                                TEXT_MAIN
                            })
                        }),
                ),
        )
        .child(when(
            || !compact(),
            move || {
                view().px_2().pb_2().child(
                    text(spec.summary)
                        .text_center()
                        .text_size(px(13.))
                        .text_color(rgb(TEXT_MUTED)),
                )
            },
        ))
}

fn painting(draft: Signal<Nation>, nation: Nation) -> View {
    view()
        .h(|| px(canvas_height()))
        .w_full()
        .child(
            native("rise.realm")
                .key("landscape")
                .absolute()
                .inset_0()
                .prop("cell", nsh_core::JsonValue::from(nation as usize)),
        )
        .child(when(
            move || draft.get() == nation,
            || {
                view()
                    .absolute()
                    .top(px(6.))
                    .right(px(6.))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(rgb(TEXT_GOLD))
                    .child(
                        text("✓")
                            .text_color(rgb(BG_PANEL))
                            .font_weight(FontWeight::BOLD),
                    )
            },
        ))
}

fn profile(nation: Nation) -> View {
    let spec = nation.spec();
    let (focus, opening) = guide(nation);
    view()
        .border_t_1()
        .border_color(rgb(EDGE))
        .pt_2()
        .flex_row()
        .gap_3()
        .items_center()
        .child(dynamic(move || {
            if compact() {
                sprite(Sprite::emblem(nation), 46.).into_element()
            } else {
                sprite(Sprite::capital(nation, rise_core::Age::Ancient), 95.).into_element()
            }
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.))
                .gap_1()
                .child(caption(focus))
                .child(
                    text(spec.power_name)
                        .font_family(SERIF)
                        .text_size(px(21.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(when(compact, move || {
                    text(spec.summary).text_sm().text_color(rgb(TEXT_MAIN))
                }))
                .child(text(opening).text_sm().text_color(rgb(TEXT_MUTED))),
        )
}

fn guide(nation: Nation) -> (&'static str, &'static str) {
    match nation {
        Nation::Rome => (
            "EXPANSION",
            "Research Civic and settle toward a contested landmark. Build several kinds of facilities nearby to extend your city’s reach.",
        ),
        Nation::Egypt => (
            "AGRICULTURE",
            "Staff more farms near a single city. Pair a Granary with Commerce so the extra Food reaches your stockpile.",
        ),
        Nation::Greece => (
            "SCHOLARSHIP",
            "Start with Science, then research Civic. Spend the savings on a second Library to speed your rise through the ages.",
        ),
        Nation::China => (
            "GROWTH",
            "Put the extra citizen to work early. Set a rally point on a deposit so new citizens start gathering straight away.",
        ),
        Nation::Persia => (
            "TRADE",
            "Connect two cities with a caravan. Use your Market to turn surplus Wealth into the goods you need to expand.",
        ),
        Nation::Japan => (
            "MOBILITY",
            "Send a scout to find lost landmarks. Set a patrol between your cities so a small force can cover both frontiers.",
        ),
    }
}
