use super::hud_button;
use crate::game::{Action, Controller, ReplayAction};
use crate::match_state::{MatchReport, NationRecord};
use crate::ui::style::{BG_PAGE, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, accent};
use nsh_core::{element::ImageSrc, prelude::*};
use rise_core::{TICKS_PER_SECOND, sim::INCOME_SECONDS};
use rise_render::history::{History, Metric, Sample, Statistics};
use std::rc::Rc;

#[derive(Clone, Copy)]
struct Review {
    history: Signal<Rc<History>>,
    index: Signal<usize>,
    metric: Signal<Metric>,
    last: usize,
}

impl Review {
    fn sample<T>(self, f: impl FnOnce(&Sample) -> T) -> Option<T> {
        self.history
            .with(|h| h.samples().get(self.index.get()).map(f))
    }

    fn time(self, index: usize) -> String {
        self.history.with(|h| {
            let seconds = h
                .samples()
                .get(index)
                .map_or(0, |sample| sample.tick.0 / u64::from(TICKS_PER_SECOND));
            crate::ui::clock(seconds)
        })
    }
}

pub(super) fn panel(
    ctrl: Controller,
    report: MatchReport,
    metric: Metric,
    index: usize,
) -> impl IntoElement {
    let history = report.history;
    let last = history.samples().len().saturating_sub(1);
    let review = Review {
        history: signal(history),
        index: signal(index.min(last)),
        metric: signal(metric),
        last,
    };
    view()
        .gap_2()
        .child(filters(review))
        .child(chart(review))
        .child(playhead(ctrl, review, report.replay_start))
        .child(dynamic(move || {
            let nations = ctrl.hud.with(|h| h.standings.nations.clone());
            review
                .sample(|frame| details(frame, review.metric.get(), &nations).into_element())
                .unwrap_or_else(|| view().into_element())
        }))
}

fn filters(review: Review) -> impl IntoElement {
    dynamic(move || {
        let mut row = view().flex_row().flex_wrap().gap_1();
        for (metric, label) in [
            (Metric::Prestige, "Prestige"),
            (Metric::Territory, "Land"),
            (Metric::Income, "Income"),
            (Metric::Population, "Population"),
        ] {
            row = row.child(hud_button(
                text(label),
                review.metric.get() == metric,
                move || review.metric.set(metric),
            ));
        }
        row
    })
}

fn chart(review: Review) -> impl IntoElement {
    let size = signal((1f32, 1f32));
    let note = move || {
        let metric = review.metric.get();
        let peak = review.history.with(|h| h.peak(metric));
        let unit = match metric {
            Metric::Income => format!(" per {INCOME_SECONDS}s"),
            Metric::Prestige => " points".into(),
            Metric::Territory => "%".into(),
            Metric::Population => " including queues".into(),
        };
        format!("Peak across nations  {peak}{unit}")
    };
    view()
        .gap_1()
        .child(
            view()
                .flex_row()
                .justify_between()
                .flex_wrap()
                .child(
                    text("Choose a point to explore the map")
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                )
                .child(text(note).text_xs().text_color(rgb(TEXT_GOLD))),
        )
        .child(
            view()
                .bg(rgb(BG_PAGE))
                .cursor_pointer()
                .on_layout(move |area: &Bounds<Points>| {
                    size.set((area.size.width.0, area.size.height.0))
                })
                .on_press(move |event: &PressEvent| {
                    let index = review
                        .history
                        .with(|h| h.index_at(event.position.x.0, size.get()));
                    review.index.set(index);
                })
                .child(
                    svg(move || {
                        let image = review
                            .history
                            .with(|h| h.graph_svg(review.metric.get(), review.index.get()));
                        ImageSrc::svg_markup(&image)
                    })
                    .w_full()
                    .h(px(116.)),
                ),
        )
}

fn replay_link(
    ctrl: Controller,
    review: Review,
    start: Option<rise_core::Tick>,
) -> impl IntoElement {
    dynamic(move || {
        let Some(start) = start else {
            return view().into_element();
        };
        let Some(tick) = review.sample(|s| s.tick) else {
            return view().into_element();
        };
        if tick < start {
            let time = crate::ui::clock(start.0 / u64::from(TICKS_PER_SECOND));
            return text(format!("Replay starts at {time}"))
                .text_xs()
                .text_color(rgb(TEXT_MUTED))
                .into_element();
        }
        hud_button(text("View in replay"), false, move || {
            ctrl.dispatch(Action::Replay(ReplayAction::OpenAt(tick)))
        })
        .into_element()
    })
}

fn playhead(ctrl: Controller, review: Review, start: Option<rise_core::Tick>) -> impl IntoElement {
    let index = review.index;
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_1()
        .flex_wrap()
        .child(hud_button(text("Start"), false, move || index.set(0)))
        .child(hud_button(text("‹"), false, move || {
            index.set(index.get().saturating_sub(1))
        }))
        .child(
            text(move || {
                format!(
                    "{}  /  {}",
                    review.time(index.get()),
                    review.time(review.last)
                )
            })
            .text_sm()
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(TEXT_GOLD)),
        )
        .child(hud_button(text("›"), false, move || {
            index.set((index.get() + 1).min(review.last))
        }))
        .child(hud_button(text("End"), false, move || {
            index.set(review.last)
        }))
        .child(replay_link(ctrl, review, start))
}

fn details(frame: &Sample, metric: Metric, nations: &[NationRecord]) -> impl IntoElement {
    let mut table = view().flex_1().min_w(px(218.)).gap_1();
    let mut order = nations
        .iter()
        .filter_map(|nation| frame.nations.get(&nation.id).map(|&stats| (nation, stats)))
        .collect::<Vec<_>>();
    order.sort_by_key(|(_, stats)| std::cmp::Reverse(metric.value(*stats)));
    for (nation, stats) in order {
        table = table.child(entry(nation, stats, metric));
    }
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap_3()
        .child(
            view()
                .gap_1()
                .items_center()
                .child(
                    svg(ImageSrc::svg_markup(&frame.map_svg()))
                        .w(px(156.))
                        .h(px(156.)),
                )
                .child(
                    text("Gold marks capitals")
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(table)
}

fn entry(n: &NationRecord, stats: Statistics, metric: Metric) -> impl IntoElement {
    let score = metric.value(stats);
    let units = if metric == Metric::Territory { "%" } else { "" };
    let caption = if stats.defeated {
        "Eliminated".to_string()
    } else {
        format!(
            "{}  ·  Cities {}  ·  Wonders {}",
            stats.age.label(),
            stats.cities,
            stats.wonders
        )
    };
    view()
        .border_l_1()
        .border_color(rgb(accent(n.id)))
        .pl_2()
        .py_1()
        .gap_1()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .justify_between()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(view().w(px(9.)).h(px(9.)).bg(rgb(accent(n.id))))
                        .child(
                            text(n.label())
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(TEXT_MAIN)),
                        ),
                )
                .child(
                    text(format!("{score}{units}"))
                        .text_sm()
                        .text_color(rgb(TEXT_GOLD)),
                ),
        )
        .child(text(caption).text_xs().text_color(rgb(TEXT_MUTED)))
}
