use super::{cards, hud_button};
use crate::{
    game::{Action, Control, Controller, Panel},
    match_state::{
        BuildChoice, HudState, QuickSelect, shortfall,
        wonders::{Bid, Entry, Wonders},
    },
    ui::style::{
        BG_PAGE, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button,
        sprite,
    },
};
use nsh_core::prelude::*;
use rise_core::{
    WONDER_VICTORY_POINTS, WonderKind,
    sim::{VICTORY_HOLD_SECONDS, VictoryRule, WonderBlock},
};
use rise_render::art::Sprite;

const JADE: u32 = 0x93e5be;

pub(super) fn open(ctrl: Controller) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Wonders)));
}

fn dismiss(ctrl: Controller) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield)));
}

pub(super) fn shortcut(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .px_2()
        .min_w(px(150.))
        .h(px(51.))
        .rounded_sm()
        .bg(rgb(BG_SECONDARY))
        .border_1()
        .border_color(rgb(EDGE))
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(TEXT_GOLD)))
        .on_press(move || open(ctrl))
        .child(sprite(Sprite::MONUMENT, 36.))
        .child(
            view()
                .gap_1()
                .child(text("World wonders").text_sm().text_color(rgb(TEXT_GOLD)))
                .child(
                    text(move || {
                        ctrl.hud.with(|h| {
                            let w = &h.catalog.wonders;
                            if let Some(p) = w.ours() {
                                format!("{}%   ·   {}s", p.percent, p.seconds)
                            } else if !w.races.is_empty() {
                                format!("{} competing", w.races.len())
                            } else {
                                "View all   ›".into()
                            }
                        })
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MAIN)),
                ),
        )
}

fn suggested(w: &Wonders) -> WonderKind {
    if let Some(bid) = w.ours().or_else(|| w.races.first()) {
        return bid.kind;
    }
    w.entries
        .iter()
        .filter(|e| e.builder.is_none() && matches!(e.blocked, None | Some(WonderBlock::Resources)))
        .min_by_key(|e| {
            (
                e.blocked.is_some(),
                std::cmp::Reverse(e.kind.spec().min_age),
            )
        })
        .map_or(WonderKind::Pyramids, |e| e.kind)
}

pub(super) fn panel(ctrl: Controller) -> impl IntoElement {
    let selected = signal(ctrl.hud.with_untracked(|h| suggested(&h.catalog.wonders)));
    let gallery = computed(move || ctrl.hud.with(|h| h.catalog.wonders.clone()));
    view()
        .gap_3()
        .child(header(ctrl))
        .child(dynamic(move || races(&gallery.get(), selected)))
        .child(dynamic(move || matrix(&gallery.get(), selected)))
        .child(dynamic(move || {
            let w = gallery.get();
            let Some(item) = w.entry(selected.get()) else {
                return view();
            };
            description(ctrl, item, &w)
        }))
        .child(when(
            || window().height.0 < 680. || window().width.0 < 640.,
            move || hud_button(text("Back to game"), false, move || dismiss(ctrl)),
        ))
}

pub(super) fn progress(h: &HudState) -> String {
    format!(
        "{} / {WONDER_VICTORY_POINTS} points  ·  {} / 1 city project",
        h.wonder_points,
        u8::from(h.catalog.wonders.completed_project)
    )
}

fn rules(h: &HudState) -> String {
    if h.standings.free_play.is_some() {
        return format!("Optional milestone  ·  {}", progress(h));
    }
    if h.standings.rules == VictoryRule::Standard && h.standings.chapter.is_none() {
        format!(
            "{}  ·  Hold both with a secure capital for {} minutes.",
            progress(h),
            VICTORY_HOLD_SECONDS / 60
        )
    } else {
        format!(
            "{} points  ·  Each wonder can belong to one nation at a time.",
            h.wonder_points
        )
    }
}

fn header(ctrl: Controller) -> View {
    let label = text("World wonders")
        .font_family(SERIF)
        .text_size(px(25.))
        .text_color(rgb(TEXT_GOLD));
    let info = text(move || ctrl.hud.with(rules))
        .text_sm()
        .text_color(rgb(TEXT_MAIN));
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(when(
            || window().width.0 > 464.,
            || sprite(Sprite::MONUMENT, 45.),
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.))
                .gap_1()
                .child(label)
                .child(info),
        )
        .child(hud_button(text("Close"), false, move || dismiss(ctrl)))
}

fn races(w: &Wonders, selected: Signal<WonderKind>) -> View {
    if w.races.is_empty() {
        return view().child(
            text("Wonders with a timer are city projects. Each sponsoring city speeds up construction.")
                .text_sm()
                .text_color(rgb(TEXT_MUTED)),
        );
    }
    let mut row = view().flex_row().gap_1().flex_wrap();
    for bid in &w.races {
        let kind = bid.kind;
        let who = bid
            .host
            .map_or_else(|| bid.name.clone(), |(_, name)| name.to_string());
        let label = format!(
            "{who}  ·  {}  ·  {}%   {}s",
            kind.spec().label,
            bid.percent,
            bid.seconds
        );
        row = row.child(hud_button(text(label), selected.get() == kind, move || {
            selected.set(kind)
        }));
    }
    row
}

fn matrix(w: &Wonders, selected: Signal<WonderKind>) -> View {
    let mut board = view().gap_1();
    let cols = if window().width.0 < 820. { 3 } else { 4 };
    for group in w.entries.chunks(cols) {
        let mut row = view().flex_row().gap_1();
        for item in group {
            let lead = w.races.iter().find(|b| b.kind == item.kind);
            row = row.child(tile(item, lead, selected));
        }
        board = board.child(row);
    }
    board
}

fn status(item: &Entry, lead: Option<&Bid>) -> (String, u32) {
    if let Some(who) = item.builder.as_ref() {
        return (format!("◆  {who}"), JADE);
    }
    if let Some(bid) = lead {
        return (
            format!("{}%   ·   {}s", bid.percent, bid.seconds),
            TEXT_GOLD,
        );
    }
    match item.blocked {
        Some(WonderBlock::Age) => (
            item.kind
                .spec()
                .min_age
                .label()
                .trim_end_matches(" Age")
                .to_owned(),
            TEXT_MUTED,
        ),
        Some(WonderBlock::InProgress) => ("Project busy".into(), TEXT_MUTED),
        Some(WonderBlock::Taken | WonderBlock::Resources | WonderBlock::Site(_)) => {
            (format!("{} pts", item.kind.spec().points), TEXT_MUTED)
        }
        None => {
            let time = item
                .forecast
                .map_or_else(|| "Instant".into(), |f| format!("{}s", f.seconds));
            (format!("{} pts  ·  {time}", item.kind.spec().points), JADE)
        }
    }
}

fn tile(item: &Entry, lead: Option<&Bid>, selected: Signal<WonderKind>) -> View {
    let kind = item.kind;
    let active = selected.get() == kind;
    let narrow = window().width.0 < 635.;
    let (note, color) = status(item, lead);
    let mut card = view()
        .flex_1()
        .min_w(px(0.))
        .items_center()
        .gap_1()
        .p_1()
        .rounded_sm()
        .bg(rgb(if active { 0x55432b } else { BG_PAGE }))
        .border_1()
        .border_color(rgb(if active { TEXT_GOLD } else { EDGE }))
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(TEXT_GOLD)))
        .on_press(move || selected.set(kind));
    let mut label = view().gap_1().min_w(px(0.));
    if narrow {
        label = label.items_center();
    } else {
        card = card.flex_row();
        label = label.flex_1();
    }
    let size = if narrow { 11. } else { 13. };
    card.child(sprite(Sprite::wonder(kind), if narrow { 42. } else { 65. }))
        .child(
            label
                .child(
                    text(kind.spec().label)
                        .text_size(px(size))
                        .text_center()
                        .text_color(rgb(TEXT_MAIN)),
                )
                .child(
                    text(note)
                        .text_size(px(size - 1.))
                        .text_center()
                        .text_color(rgb(color)),
                ),
        )
}

fn benefits(item: &Entry) -> View {
    let kind = item.kind;
    let wide = window().width.0 >= 730.;
    view()
        .flex_row()
        .gap_2()
        .items_center()
        .child(sprite(Sprite::wonder(kind), if wide { 88. } else { 56. }))
        .child(
            view()
                .flex_1()
                .gap_1()
                .min_w(px(0.))
                .child(
                    text(kind.spec().label)
                        .font_family(SERIF)
                        .text_size(px(21.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(
                    text(cards::wonder_benefits(item))
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                ),
        )
}

fn description(ctrl: Controller, item: &Entry, w: &Wonders) -> View {
    let kind = item.kind;
    let mut frame = view().gap_3().bg(rgb(BG_PAGE)).p_3().rounded_sm();
    let wide = window().width.0 >= 730.;
    let mut notes = view().gap_2().min_w(px(0.));
    let mut order = view().gap_2();
    if wide {
        frame = frame.flex_row();
        notes = notes.flex_1();
        order = order.w(px(288.));
    }
    notes = notes.child(benefits(item));
    if let (Some(forecast), Some(patronage)) = (item.forecast, kind.spec().patronage) {
        let help = if item.sponsors.is_empty() {
            format!(
                "Build a {} in a city to speed up construction.",
                patronage.building.spec().label
            )
        } else {
            let cities = item
                .sponsors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Sponsored by {cities}   ·   +{} {} every {}s",
                forecast.income,
                forecast.resource.label(),
                rise_core::sim::INCOME_SECONDS
            )
        };
        notes = notes.child(text(help).text_sm().text_color(rgb(JADE)));
        if item.builder.is_none() {
            order = order.child(
                text(format!(
                    "{}   ·   {}s   ·   {}",
                    kind.spec().min_age.label(),
                    forecast.seconds,
                    super::counted(forecast.sponsors as usize, "sponsor", "sponsors")
                ))
                .text_xs()
                .text_color(rgb(TEXT_GOLD)),
            );
        }
    }
    if item.builder.is_none() {
        order = order.child(cards::price(ctrl, &cards::charges(kind.spec().cost)).flex_wrap());
    }
    frame
        .child(notes)
        .child(order.child(decision(ctrl, item, w)))
}

fn decision(ctrl: Controller, item: &Entry, w: &Wonders) -> View {
    let kind = item.kind;
    let mut panel = view().gap_2();
    if let Some(builder) = item.builder.as_ref() {
        return panel.child(
            text(format!("Built by {builder}"))
                .text_sm()
                .text_color(rgb(JADE)),
        );
    }
    if let Some(project) = w.ours().filter(|bid| bid.kind == kind)
        && let Some((city, name)) = project.host
    {
        return panel
            .child(
                text("Keep the host city secure until construction finishes.")
                    .text_sm()
                    .text_color(rgb(TEXT_MUTED)),
            )
            .child(hud_button(
                text(format!("Visit {name}   ›")),
                false,
                move || {
                    dismiss(ctrl);
                    ctrl.dispatch(Action::QuickSelect(QuickSelect::Entity(city)));
                },
            ));
    }
    if item.forecast.is_some() {
        panel=panel.child(text("Place near a secure city. Lose the race or the host city and your payment is refunded.").text_xs().text_color(rgb(TEXT_MUTED)));
    }
    panel.child(dynamic(move || {
        ctrl.hud.with(|h| {
            if let Some(reason) = barrier(h, kind) {
                return text(reason)
                    .text_sm()
                    .text_color(rgb(0xffb489))
                    .into_element();
            }
            view()
                .flex_row()
                .child(button("Choose site", Emphasis::Primary, move || {
                    dismiss(ctrl);
                    ctrl.dispatch(Action::StartBuild(BuildChoice::Wonder(kind)));
                }))
                .into_element()
        })
    }))
}

fn barrier(h: &HudState, kind: WonderKind) -> Option<String> {
    if h.winner.is_some() || h.standings.defeated {
        return Some("Match complete".into());
    }
    let w = &h.catalog.wonders;
    match w.entry(kind)?.blocked? {
        WonderBlock::Age => Some(format!("Requires {}", kind.spec().min_age.label())),
        WonderBlock::InProgress => w.card_status(kind),
        WonderBlock::Resources => shortfall(h.resources, kind.spec().cost),
        WonderBlock::Site(_) => Some("Site unavailable".into()),
        WonderBlock::Taken => Some("Already built".into()),
    }
}
