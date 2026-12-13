use super::{Controller, HudState, MatchReport, Metric, Tab, summary, title};
use crate::ui::style::{BG_SECONDARY, EDGE, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED};
use nsh_core::prelude::*;
use rise_core::{
    TICKS_PER_SECOND,
    sim::{INCOME_SECONDS, Victory},
};
use rise_render::history::Peak;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Epilogue {
    Triumph,
    Observatory,
    Gardens,
    Ruins,
}

impl Epilogue {
    fn for_match(h: &HudState) -> Self {
        if !h.player_won {
            return Self::Ruins;
        }
        match h.standings.method {
            Some(Victory::Science) => Self::Observatory,
            Some(Victory::Wonders | Victory::Territory | Victory::Mission) => Self::Gardens,
            Some(Victory::Conquest | Victory::Prestige) | None => Self::Triumph,
        }
    }
}

pub(super) fn heading(ctrl: Controller) -> View {
    let scene = computed(move || ctrl.hud.with(Epilogue::for_match));
    let wide = || window().width.0 > 590.;
    let detail = move || {
        text(move || ctrl.hud.with(summary))
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(TEXT_MAIN))
    };
    view()
        .gap_2()
        .child(
            view()
                .min_h(|| px((window().width.0 * 0.21).clamp(76., 140.)))
                .overflow_hidden()
                .rounded_sm()
                .justify_center()
                .px_4()
                .py_2()
                .gap_1()
                .child(dynamic(move || {
                    native("rise.epilogue")
                        .key("ending")
                        .absolute()
                        .inset_0()
                        .prop("row", nsh_core::JsonValue::from(scene.get() as usize))
                }))
                .child(
                    text(move || ctrl.hud.with(title))
                        .font_family(SERIF)
                        .text_size(move || px(if wide() { 42. } else { 30. }))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(when(wide, move || view().max_w(px(320.)).child(detail()))),
        )
        .child(when(move || !wide(), move || detail().text_center()))
}

pub(super) fn peaks(report: &MatchReport, selected: Signal<Tab>) -> View {
    let mut row = view().flex_row().gap_1();
    for metric in [Metric::Territory, Metric::Population, Metric::Income] {
        if let Some(point) = report.history.personal_peak(report.player, metric) {
            row = row.child(peak(point, move || {
                selected.set(Tab::History(metric, point.index))
            }));
        }
    }
    row
}

fn peak(point: Peak, on_press: impl Fn() + 'static) -> View {
    let Peak {
        tick,
        metric,
        value,
        ..
    } = point;
    let seconds = tick.0 / u64::from(TICKS_PER_SECOND);
    let (label, number) = match metric {
        Metric::Territory => ("Peak land", format!("{value}%")),
        Metric::Income => ("Peak income", format!("{value}/{INCOME_SECONDS}s")),
        Metric::Population => ("Peak population", value.to_string()),
        Metric::Prestige => ("Peak score", value.to_string()),
    };
    let compact = || window().width.0 < 530.;
    view()
        .flex_1()
        .gap_1()
        .items_center()
        .justify_center()
        .py_2()
        .rounded_sm()
        .bg(rgb(BG_SECONDARY))
        .border_1()
        .border_color(rgb(EDGE))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x234949)).border_color(rgb(TEXT_GOLD)))
        .on_press(on_press)
        .child(
            text(label)
                .text_size(move || px(if compact() { 10. } else { 12. }))
                .text_color(rgb(TEXT_MAIN)),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .items_center()
                .gap_1()
                .child(
                    text(number)
                        .text_size(move || px(if compact() { 13. } else { 17. }))
                        .text_color(rgb(TEXT_GOLD))
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    text(format!("{}  ›", crate::ui::clock(seconds)))
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                ),
        )
}
