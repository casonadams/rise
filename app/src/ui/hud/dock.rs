use super::{
    Deck, cards, contextual_deck, garrison_controls, hud_button, order_hint, research_status,
    tower_research_controls,
};
use crate::game::{Action, Controller, TacticalAction};
use crate::match_state::{CommandMode, HudState};
use crate::ui::style::{BG_PANEL, EDGE, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, sprite};
use nsh_core::prelude::*;
use rise_core::{BuildingKind, Exchange, TICKS_PER_SECOND, TechTrack, UnitKind, WonderKind};
use rise_render::art::Sprite;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layout {
    rows: usize,
    columns: usize,
    portrait: bool,
}

impl Layout {
    fn current() -> Self {
        let size = window();
        if size.height.0 < 540. && size.width.0 >= 620. {
            return Self {
                rows: 1,
                columns: ((size.width.0 - 180.) / 128.).floor() as usize,
                portrait: false,
            };
        }
        let portrait = size.width.0 >= 1180.;
        let columns = ((size.width.0 - if portrait { 344. } else { 124. }) / 128.).floor() as usize;
        let rows = if !portrait && size.width.0 >= 900. && size.height.0 >= 675. {
            3
        } else {
            2
        };
        Self {
            rows,
            columns: columns.max(1),
            portrait,
        }
    }
}

fn stacked() -> bool {
    window().width.0 < 620.
}

fn dock_height() -> f32 {
    if stacked() {
        let rows = if window().height.0 < 610. { 1. } else { 2. };
        36. + 56. * rows
    } else {
        56. * Layout::current().rows as f32
    }
}

pub(super) fn dock(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let context = computed(move || ctrl.hud.with(contextual_deck));
    view()
        .flex_row()
        .gap_2()
        .items_center()
        .h(|| px(dock_height()))
        .child(when(|| Layout::current().portrait, move || selection(ctrl)))
        .child(dynamic(move || {
            let active = deck.get().unwrap_or_else(|| context.get());
            let options = match active {
                Deck::Find => {
                    return view()
                        .flex_1()
                        .h_full()
                        .child(scroll().key("find").flex_1().child(super::shortcut_rows(
                            ctrl,
                            deck,
                            super::group_controls(ctrl, deck, assigning),
                        )));
                }
                Deck::Orders => orders(ctrl, deck).into_element(),
                Deck::Build => build(ctrl).into_element(),
                Deck::Research => research(ctrl).into_element(),
                Deck::Wonders => wonders(ctrl).into_element(),
            };
            let bar = if stacked() {
                view().gap_1()
            } else {
                view().flex_row().gap_2()
            };
            bar.flex_1()
                .h_full()
                .child(tabs(ctrl, deck, active))
                .child(scroll().key(format!("{active:?}")).flex_1().child(options))
        }))
}

fn tab_layout() -> View {
    if stacked() {
        view().h(px(32.)).flex_row().gap_1()
    } else if Layout::current().rows == 1 {
        view()
            .w(px(148.))
            .flex_row()
            .flex_wrap()
            .gap_1()
            .justify_center()
    } else {
        view().w(px(92.)).gap_1().justify_center()
    }
}

fn tabs(ctrl: Controller, deck: Signal<Option<Deck>>, active: Deck) -> impl IntoElement {
    let compact = Layout::current().rows == 1;
    let mut list = tab_layout();
    for (mode, label) in [
        (Deck::Orders, "Orders"),
        (Deck::Build, "Build"),
        (Deck::Research, "Research"),
        (Deck::Wonders, "Wonders"),
    ] {
        let current = active == mode;
        let tab = if compact {
            view().w(px(72.)).h(px(26.))
        } else {
            view().flex_1()
        };
        list = list.child(
            tab.items_center()
                .justify_center()
                .rounded_xs()
                .bg(rgb(if current { 0x23454a } else { BG_PANEL }))
                .border_l_1()
                .border_color(rgb(if current { TEXT_GOLD } else { EDGE }))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x2c5354)))
                .on_press(move || {
                    ctrl.hint.set(None);
                    deck.set(Some(mode));
                    ctrl.dispatch(Action::Tactical(TacticalAction::Cancel));
                })
                .child(
                    text(label)
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(if current { TEXT_GOLD } else { TEXT_MUTED })),
                ),
        );
    }
    list
}

fn experience(ctrl: Controller) -> impl IntoElement {
    text(move || {
        ctrl.hud.with(|h| {
            if let Some(record) = h.selection.rank {
                let rank = record.rank();
                return match rank.next_threshold() {
                    Some(next) => format!("{}  {}/{next}", rank.label(), record.experience()),
                    None => format!("{}   +{}%", rank.label(), rank.attack_bonus()),
                };
            }
            if h.selection.promoted > 0 {
                return format!("{} promoted", h.selection.promoted);
            }
            String::new()
        })
    })
    .text_xs()
    .text_color(rgb(TEXT_GOLD))
}

fn status_line(h: &HudState) -> String {
    if let Some((_, slots)) = h.selection.slots {
        format!("{} / {} working", slots.assigned, slots.capacity)
    } else if h.selected_count == 0 {
        super::counted(h.selection.army, "soldier", "troops")
    } else {
        h.selection.activity.into()
    }
}

fn health_meter(ctrl: Controller) -> View {
    super::meter(move || {
        ctrl.hud.with(|h| {
            let (current, max) = h.selection.health.unwrap_or_default();
            let color = match (current * 100).checked_div(max) {
                Some(0..=25) | None => super::HUD_CAPPED,
                Some(26..=50) => TEXT_GOLD,
                Some(_) => 0x84dbac,
            };
            (current, max, color)
        })
    })
    .mr_2()
}

fn portrait(ctrl: Controller) -> impl IntoElement {
    let portrait = computed(move || {
        ctrl.hud.with(|h| {
            h.selection
                .icon
                .unwrap_or_else(|| Sprite::emblem(h.selection.nation))
        })
    });
    view()
        .w(px(84.))
        .h(px(96.))
        .items_center()
        .justify_center()
        .child(native("rise.portrait").absolute().inset_0())
        .child(dynamic(move || sprite(portrait.get(), 76.)))
}

pub(super) fn selection_title(h: &HudState) -> String {
    let label = match h.selected_count {
        0 => return format!("{}   ·   {}", h.selection.nation.spec().name, h.age.label()),
        1 => h.selected_label.clone(),
        n => format!("{n} units selected"),
    };
    if !Layout::current().portrait
        && let Some((hp, max)) = h.selection.health
    {
        return format!("{label}  ·  {hp}/{max} HP");
    }
    label
}

fn selection(ctrl: Controller) -> impl IntoElement {
    view()
        .w(px(219.))
        .h_full()
        .flex_row()
        .items_center()
        .gap_2()
        .border_r_1()
        .border_color(rgb(EDGE))
        .child(portrait(ctrl))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text(move || {
                        ctrl.hud.with(|h| match h.selected_count {
                            0 => h.selection.nation.spec().name.into(),
                            1 => h.selected_label.clone(),
                            n => format!("{n} units"),
                        })
                    })
                    .font_family(SERIF)
                    .text_size(px(18.))
                    .text_color(rgb(TEXT_GOLD)),
                )
                .child(
                    text(move || {
                        ctrl.hud.with(|h| {
                            h.selection.health.map_or_else(
                                || super::counted(h.selection.villagers, "citizen", "citizens"),
                                |(hp, max)| format!("{hp} / {max} HP"),
                            )
                        })
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MAIN)),
                )
                .child(when(
                    move || ctrl.hud.with(|h| h.selection.health.is_some()),
                    move || health_meter(ctrl),
                ))
                .child(
                    text(move || ctrl.hud.with(status_line))
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                )
                .child(when(
                    move || {
                        ctrl.hud
                            .with(|h| h.selection.rank.is_some() || h.selection.promoted > 0)
                    },
                    move || experience(ctrl),
                )),
        )
}

fn grid() -> View {
    view().flex_row().flex_wrap().gap_1().items_center()
}

fn build(ctrl: Controller) -> impl IntoElement {
    let page = signal(0usize);
    let blueprints = computed(move || {
        ctrl.hud
            .with(|h| BuildingKind::ALL.map(|kind| h.catalog.supports(kind)))
    });
    dynamic(move || {
        let layout = Layout::current();
        let capacity = layout.rows * layout.columns;
        let allowed = blueprints.get();
        let buildings = BuildingKind::ALL
            .into_iter()
            .filter(|&kind| allowed[kind as usize]);
        let count = buildings.clone().count();
        let per_page = if super::compact() || capacity >= count {
            count
        } else {
            capacity - 1
        };
        let pages = count.div_ceil(per_page);
        let current = page.get() % pages;
        let mut row = grid();
        for kind in buildings.skip(current * per_page).take(per_page) {
            row = row.child(cards::building(ctrl, kind));
        }
        if pages > 1 {
            let label = format!("More  {}/{pages}  ›", current + 1);
            row = row.child(hud_button(text(label), false, move || {
                page.set((current + 1) % pages)
            }));
        }
        row
    })
}

pub(super) fn garrison(ctrl: Controller) -> impl IntoElement {
    when(
        move || ctrl.hud.with(|h| h.can_build),
        move || {
            dynamic(move || {
                hud_button(
                    text("Garrison"),
                    ctrl.hud.with(|h| h.command_mode == CommandMode::Garrison),
                    move || ctrl.dispatch(Action::Tactical(TacticalAction::StartGarrison)),
                )
            })
        },
    )
}

fn wonders(ctrl: Controller) -> impl IntoElement {
    let mut row = grid().child(super::wonders::shortcut(ctrl));
    for kind in WonderKind::ALL {
        row = row.child(cards::wonder(ctrl, kind));
    }
    row
}

fn research(ctrl: Controller) -> impl IntoElement {
    let mut row = grid();
    for track in TechTrack::ALL {
        row = row.child(cards::tech(ctrl, track));
    }
    let jobs = computed(move || {
        ctrl.hud.with(|h| {
            h.research
                .iter()
                .map(|(project, _)| *project)
                .collect::<Vec<_>>()
        })
    });
    view()
        .gap_2()
        .child(
            row.child(cards::advance(ctrl))
                .child(super::research::shortcut(ctrl))
                .child(super::council::status(ctrl)),
        )
        .child(dynamic(move || {
            let projects = jobs.get();
            let mut line = grid();
            for project in projects {
                line = line.child(cards::cancel(ctrl, project)).child(
                    text(move || {
                        ctrl.hud
                            .with(|h| research_status(h, project).unwrap_or_default())
                    })
                    .text_sm()
                    .text_color(rgb(TEXT_GOLD)),
                );
            }
            line
        }))
        .child(when(
            move || ctrl.hud.with(|h| h.research.is_empty()),
            move || {
                text(move || {
                    ctrl.hud.with(|h| {
                        if h.catalog.has(BuildingKind::Library) {
                            "Research in parallel by building more Libraries."
                        } else {
                            "Build a Library to start research."
                        }
                    })
                })
                .text_sm()
                .text_color(rgb(TEXT_MUTED))
            },
        ))
}

fn trade_routes(ctrl: Controller) -> impl IntoElement {
    when(
        move || {
            ctrl.hud.with(|h| {
                matches!(
                    h.selected_building,
                    Some(BuildingKind::Market | BuildingKind::Harbor)
                ) || h
                    .selection
                    .members
                    .iter()
                    .any(|(kind, _)| kind.trade_terminal().is_some())
            })
        },
        move || {
            hud_button(text("Trade  ⇧T"), false, move || {
                super::strategy::open_trade(ctrl)
            })
        },
    )
}

fn orders(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let focus = computed(move || ctrl.hud.with(|h| (h.selected_count, h.selected_building)));
    dynamic(move || {
        let (count, selected) = focus.get();
        if count == 0 {
            return advice(ctrl, deck).into_element();
        }
        let mut row = grid().child(trade_routes(ctrl));
        if let Some(producer) = selected {
            if producer == BuildingKind::Airfield {
                for service in rise_core::sim::AirService::ALL {
                    row = row.child(cards::flight(ctrl, service));
                }
            }
            for unit in UnitKind::ALL.into_iter().filter(|&u| producer.can_train(u)) {
                row = row.child(cards::train(ctrl, unit));
            }
            row = row
                .child(super::district::controls(ctrl, deck))
                .child(super::cities::shortcut(ctrl))
                .child(garrison_controls(ctrl))
                .child(tower_research_controls(ctrl))
                .child(super::production::controls(ctrl));
        } else {
            row = row.child(super::maneuvers::buttons(ctrl));
        }
        view()
            .gap_2()
            .child(row)
            .child(trade_controls(ctrl))
            .child(when(
                move || ctrl.hud.with(|h| h.selection.members.len() > 1),
                move || super::maneuvers::composition(ctrl),
            ))
            .child(when(
                move || ctrl.hud.with(|h| h.selection.members.len() <= 1),
                move || {
                    text(move || ctrl.hud.with(order_hint))
                        .text_sm()
                        .text_color(rgb(TEXT_MUTED))
                },
            ))
            .into_element()
    })
}

fn trade_controls(ctrl: Controller) -> impl IntoElement {
    let deals = computed(move || ctrl.hud.with(|h| h.catalog.trades.clone()));
    dynamic(move || {
        let mut row = grid();
        for (action, quote) in deals.get() {
            let (verb, kind, cash, goods) = match action {
                Exchange::Buy(kind) => {
                    ("Buy", kind, quote.price.wealth, quote.receives.amount(kind))
                }
                Exchange::Sell(kind) => (
                    "Sell",
                    kind,
                    quote.receives.wealth,
                    quote.price.amount(kind),
                ),
            };
            let label = format!("{verb} {goods} {} · {cash} gold", kind.label());
            row = row.child(hud_button(text(label), false, move || {
                ctrl.dispatch(Action::Tactical(TacticalAction::Trade(
                    crate::game::TradeAction::Exchange(action),
                )))
            }));
        }
        row
    })
}

fn opening_orders(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let first = computed(move || {
        ctrl.hud.with(|h| {
            if ctrl.objective.get().is_some()
                || h.standings.alert.is_some()
                || h.standings.leader().is_some()
                || h.standings.chapter.is_some()
                || h.age != rise_core::Age::Ancient
                || !h.catalog.has(BuildingKind::Library)
                || h.tech.science > 0 && h.tech.civic > 0
            {
                return None;
            }
            h.catalog.opening_city.map(|(city, _)| city)
        })
    });
    dynamic(move || {
        let width = window().width.0;
        if let Some(city) = first.get()
            && width >= 630.
        {
            return view()
                .flex_row()
                .gap_2()
                .items_center()
                .child(cards::tech(ctrl, TechTrack::Science))
                .child(cards::tech(ctrl, TechTrack::Civic))
                .child(cards::first_citizen(ctrl, city))
                .child(when(
                    || window().width.0 >= 980.,
                    move || cards::advance(ctrl),
                ))
                .into_element();
        }
        next_goal(ctrl, deck).into_element()
    })
}

fn advice(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(view().flex_1().child(opening_orders(ctrl, deck)))
                .child(when(
                    move || ctrl.hud.with(|h| h.catalog.explorer.is_some()),
                    move || send_scout(ctrl),
                )),
        )
        .child(
            text(move || ctrl.hud.with(frontier))
                .text_size(|| px(if window().width.0 >= 580. { 14. } else { 11. }))
                .text_color(rgb(TEXT_MUTED)),
        )
}

fn send_scout(ctrl: Controller) -> View {
    let guide = || window().width.0 >= 870. && Layout::current().rows > 1;
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .p_2()
        .border_1()
        .border_color(rgb(TEXT_GOLD))
        .rounded_sm()
        .bg(rgb(0x183c3b))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x27534d)))
        .on_press(move || {
            ctrl.dispatch(Action::Tactical(TacticalAction::Direct(
                crate::match_state::FieldOrder::Explore,
            )))
        })
        .child(when(
            || window().width.0 >= 470.,
            || sprite(Sprite::COMPASS, 34.),
        ))
        .child(
            view()
                .gap_1()
                .child(
                    text(|| {
                        if super::compact() {
                            "Explore"
                        } else {
                            "Send scout    Q"
                        }
                    })
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT_GOLD)),
                )
                .child(when(guide, || {
                    text("Reveal the map and survey ruins")
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN))
                })),
        )
}

fn next_goal(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let next = computed(move || {
        let goal = ctrl.objective.get();
        ctrl.hud.with(|h| {
            let step = super::adviser::Step::suggest(h, goal);
            (step.icon(h), step)
        })
    });
    dynamic(move || {
        let (icon, step) = next.get();
        let (action, label, detail) = (step.destination, step.title, step.detail);
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .p_2()
            .bg(rgb(BG_PANEL))
            .border_l_1()
            .border_color(rgb(TEXT_GOLD))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x204247)))
            .on_press(move || super::adviser::route(ctrl, deck, action))
            .child(when(
                || window().width.0 >= 530.,
                move || {
                    sprite(
                        icon,
                        if Layout::current().rows == 1 {
                            30.
                        } else {
                            40.
                        },
                    )
                },
            ))
            .child(
                view()
                    .flex_1()
                    .gap_1()
                    .child(
                        text(label)
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT_GOLD)),
                    )
                    .child(when(
                        || window().width.0 >= 510. && Layout::current().rows > 1,
                        move || text(detail).text_sm().text_color(rgb(TEXT_MAIN)),
                    )),
            )
            .child(text("Go  ›").text_sm().text_color(rgb(TEXT_GOLD)))
    })
}

fn frontier(h: &HudState) -> String {
    if h.standings.free_play.is_some() {
        return "Free Play  ·  Open Goals for milestones and history.".into();
    }
    let grace = u64::from(h.selection.grace).saturating_sub(h.tick / u64::from(TICKS_PER_SECOND));
    let threat = if grace > 0 {
        format!("Rival attacks possible in {}:{:02}", grace / 60, grace % 60)
    } else {
        "Rivals can attack".into()
    };
    let count = h.selection.rivals;
    let rivals = if count == 1 { "rival" } else { "rivals" };
    if window().width.0 < 580. {
        return format!("{count} {rivals}  ·  {threat}");
    }
    format!("{count} {rivals}  ·  {threat}  ·  Open Goals to see victory conditions and standings.")
}
