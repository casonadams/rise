use nsh_core::prelude::*;
use rise_core::sim::{AllegianceStatus, IncomeReading};
use rise_core::{
    Age, BuildingKind, ResearchOrder, ResearchProject, ResourceKind, TICKS_PER_SECOND, TechLevels,
    TechTrack, UnitKind, WonderKind,
};
use rise_render::SelectRect;

use crate::game::{Action, Controller, TacticalAction};
use crate::match_state::{
    BuildChoice, CombatControls, CommandMode, HudState, QuickSelect, TowerResearch,
};
use crate::ui::style::{BG_PAGE, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, pressable, stat_pill};

const HUD_PANEL: u32 = 0x1b211f;
const HUD_CONTROL: u32 = 0x2a332f;
const HUD_EDGE: u32 = 0x57645b;
const HUD_GOLD: u32 = 0xe7cc8f;
const HUD_CAPPED: u32 = 0xf87171;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deck {
    Orders,
    Build,
    Research,
}

pub(crate) fn screen(ctrl: Controller) -> impl IntoElement {
    let deck = signal(None);
    let assigning = signal(false);
    view()
        .flex_1()
        .child(top_bar(ctrl))
        .child(battlefield(ctrl, deck, assigning))
        .child(bottom_bar(ctrl, deck, assigning))
}

fn hud_button(label: Text, active: bool, on_press: impl Fn() + 'static) -> impl IntoElement {
    let surface = view()
        .px_2()
        .py_1()
        .rounded_sm()
        .border_1()
        .border_color(rgb(if active { HUD_GOLD } else { HUD_EDGE }))
        .bg(rgb(if active { HUD_GOLD } else { HUD_CONTROL }));
    pressable(
        surface,
        label,
        if active { HUD_PANEL } else { TEXT_MAIN },
        on_press,
    )
}

fn top_bar(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_1()
        .border_b_1()
        .border_color(rgb(HUD_EDGE))
        .bg(rgb(HUD_PANEL))
        .child(resource_strip(ctrl))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(move || {
                        let age = ctrl.hud.with(|h| h.age.label());
                        match ctrl.room_code.get() {
                            Some(code) => format!("Room {code}  |  {age}"),
                            None => age.into(),
                        }
                    })
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(HUD_GOLD)),
                )
                .child(hud_button(text("Menu"), false, move || {
                    ctrl.dispatch(Action::Leave);
                })),
        )
}

fn age_button_label(hud: &HudState) -> String {
    let Some(next) = hud.age.next() else {
        return "Final Age".into();
    };
    if let Some(status) = research_status(hud, ResearchProject::AdvanceTo(next)) {
        return format!("{} {status}", next.label());
    }
    let missing = hud.tech.classical_techs_missing();
    if next == Age::Classical && missing != 0 {
        let required = TechLevels::CLASSICAL_TECH_REQUIREMENT;
        return format!("Classical: {}/{required} techs", required - missing);
    }
    format!("Research {}", next.label())
}

fn research_status(hud: &HudState, project: ResearchProject) -> Option<String> {
    hud.research
        .iter()
        .find(|(queued, _)| *queued == project)
        .map(|(_, ticks)| match ticks {
            Some(ticks) => format!("{}s", ticks.div_ceil(TICKS_PER_SECOND)),
            None => "Queued".into(),
        })
}

fn allegiance_label(tower: TowerResearch) -> String {
    match tower.allegiance {
        AllegianceStatus::Available => format!(
            "Research Allegiance ({} metal, {} wealth)",
            tower.cost.metal, tower.cost.wealth
        ),
        AllegianceStatus::Researching(ticks) => {
            format!("Allegiance research: {}s", ticks.div_ceil(TICKS_PER_SECOND))
        }
        AllegianceStatus::Complete => format!(
            "Allegiance complete: {} HP attrition per pulse",
            tower.damage
        ),
    }
}

fn income_label(income: IncomeReading) -> String {
    match income.limit {
        Some(limit) if income.capped => format!("+{}/{limit} CAPPED", income.earned),
        Some(limit) => format!("+{}/{limit}", income.earned),
        None => format!("+{} uncapped", income.earned),
    }
}

fn resource_pill(ctrl: Controller, kind: ResourceKind) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .rounded_xs()
        .bg(rgb(BG_PAGE))
        .child(text(kind.label()).text_xs().text_color(rgb(TEXT_MUTED)))
        .child(
            text(move || ctrl.hud.with(|h| h.resources.amount(kind).to_string()))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(dynamic(move || {
            let income = ctrl.hud.with(|h| h.income[kind as usize]);
            text(income_label(income))
                .text_xs()
                .text_color(rgb(if income.capped { HUD_CAPPED } else { TEXT_MAIN }))
                .into_element()
        }))
}

fn resource_strip(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().items_center().gap_1().child(
        text("Income / 30s game time")
            .text_xs()
            .text_color(rgb(TEXT_MUTED)),
    );
    for kind in ResourceKind::ALL {
        row = row.child(resource_pill(ctrl, kind));
    }
    row.child(stat_pill("Pop", move || {
        ctrl.hud.with(|h| format!("{}/{}", h.pop_used, h.pop_cap))
    }))
    .child(stat_pill("WP", move || {
        ctrl.hud.with(|h| h.wonder_points.to_string())
    }))
}

fn tech_strip(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().items_center().gap_1();
    for track in TechTrack::ALL {
        row = row.child(hud_button(
            text(move || {
                ctrl.hud.with(|hud| {
                    let label = track.label();
                    let level = hud.tech.level(track);
                    match research_status(hud, ResearchProject::Technology(track)) {
                        Some(status) => format!("{label} {level} ({status})"),
                        None => format!("{label} {level}"),
                    }
                })
            }),
            false,
            move || ctrl.dispatch(Action::Research(ResearchOrder::Library(track))),
        ));
    }
    row
}

fn battlefield(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    native("rise.viewport")
        .flex_1()
        .on_native_event(move |e: &NativeEvent| match &*e.name {
            "click" => {
                let x = e.data["x"].as_f64().unwrap_or(0.0) as f32;
                let y = e.data["y"].as_f64().unwrap_or(0.0) as f32;
                let button = e.data["button"].as_u64().unwrap_or(0) as u8;
                if button == 0 {
                    assigning.set(false);
                    deck.set(None);
                }
                ctrl.dispatch(Action::Click { x, y, button });
            }
            "hover" => {
                let x = e.data["x"].as_f64().unwrap_or(0.0) as f32;
                let y = e.data["y"].as_f64().unwrap_or(0.0) as f32;
                ctrl.dispatch(Action::Hover { x, y });
            }
            "box_preview" => ctrl.dispatch(Action::BoxPreview(parse_rect(e))),
            "box_select" => {
                assigning.set(false);
                deck.set(None);
                ctrl.dispatch(Action::BoxSelect(parse_rect(e)));
            }
            "cancel" => {
                deck.set(None);
                assigning.set(false);
                ctrl.dispatch(Action::Tactical(TacticalAction::Cancel));
            }
            "quick_select" => {
                let Some(target) = e.data["target"].as_str().and_then(quick_target) else {
                    return;
                };
                assigning.set(false);
                quick_select(ctrl, deck, target);
            }
            "assign_group" | "recall_group" => group_key(ctrl, deck, assigning, e),
            "start_attack" => arm_attack(ctrl, deck),
            "pan" => {
                let dx = e.data["dx"].as_f64().unwrap_or(0.0) as f32;
                let dy = e.data["dy"].as_f64().unwrap_or(0.0) as f32;
                ctrl.dispatch(Action::Pan { dx, dy });
            }
            "zoom" => {
                let delta = e.data["delta"].as_f64().unwrap_or(0.0) as f32;
                ctrl.dispatch(Action::Zoom { delta });
            }
            _ => {}
        })
}

fn quick_target(name: &str) -> Option<QuickSelect> {
    match name {
        "idle_citizen" => Some(QuickSelect::IdleCitizen),
        "scout" => Some(QuickSelect::Scout),
        "military" => Some(QuickSelect::Military),
        "library" => Some(QuickSelect::Library),
        "city" => Some(QuickSelect::City),
        _ => None,
    }
}

fn group_key(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
    e: &NativeEvent,
) {
    let Some(slot) = e.data["slot"].as_u64().filter(|&slot| slot < 10) else {
        return;
    };
    assigning.set(false);
    if &*e.name == "assign_group" {
        ctrl.dispatch(Action::Tactical(TacticalAction::AssignGroup(slot as usize)));
    } else {
        deck.set(None);
        ctrl.dispatch(Action::Tactical(TacticalAction::RecallGroup(slot as usize)));
    }
}

fn parse_rect(e: &NativeEvent) -> SelectRect {
    SelectRect {
        x0: e.data["x0"].as_f64().unwrap_or(0.0) as f32,
        y0: e.data["y0"].as_f64().unwrap_or(0.0) as f32,
        x1: e.data["x1"].as_f64().unwrap_or(0.0) as f32,
        y1: e.data["y1"].as_f64().unwrap_or(0.0) as f32,
    }
}

fn quick_select(ctrl: Controller, deck: Signal<Option<Deck>>, target: QuickSelect) {
    deck.set(None);
    ctrl.dispatch(Action::QuickSelect(target));
}

fn quick_select_strip(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().items_center().gap_1().child(
        text("Find")
            .px_1()
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(TEXT_MUTED)),
    );
    for (label, target) in [
        ("City  C", QuickSelect::City),
        ("Library  L", QuickSelect::Library),
        ("Scout  '", QuickSelect::Scout),
        ("Next Military  ,", QuickSelect::Military),
    ] {
        row = row.child(hud_button(text(label), false, move || {
            quick_select(ctrl, deck, target);
        }));
    }
    row.child(hud_button(
        text(move || {
            ctrl.hud
                .with(|h| format!("Idle Citizens  .  {}", h.idle_citizens))
        }),
        false,
        move || quick_select(ctrl, deck, QuickSelect::IdleCitizen),
    ))
}

fn group_controls(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let groups = computed(move || ctrl.hud.with(|h| h.group_sizes));
    let can_assign = computed(move || {
        ctrl.hud
            .with(|h| h.selected_count != 0 && h.selected_building.is_none())
    });
    dynamic(move || {
        let assigning_group = can_assign.get() && assigning.get();
        let mut row = view().flex_row().flex_wrap().items_center().gap_1();
        if can_assign.get() {
            let label = if assigning_group {
                "Cancel Set Group"
            } else {
                "Set Group"
            };
            row = row.child(hud_button(text(label), assigning_group, move || {
                assigning.set(!assigning_group);
            }));
        }
        for (slot, count) in groups.get().into_iter().enumerate() {
            if assigning_group || count != 0 {
                let label = if assigning_group {
                    format!("Set {slot}")
                } else {
                    format!("Group {slot} ({count})")
                };
                row = row.child(hud_button(text(label), false, move || {
                    if assigning_group {
                        assigning.set(false);
                        ctrl.dispatch(Action::Tactical(TacticalAction::AssignGroup(slot)));
                    } else {
                        deck.set(None);
                        ctrl.dispatch(Action::Tactical(TacticalAction::RecallGroup(slot)));
                    }
                }));
            }
        }
        row
    })
}

fn arm_attack(ctrl: Controller, deck: Signal<Option<Deck>>) {
    deck.set(None);
    ctrl.dispatch(Action::Tactical(TacticalAction::StartAttack));
}

fn bottom_bar(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let playing = computed(move || ctrl.hud.with(|h| h.winner.is_none()));
    let timeline = computed(move || {
        ctrl.hud
            .with(|h| (h.cities, h.tick / u64::from(TICKS_PER_SECOND), h.attrition))
    });
    view()
        .gap_1()
        .px_3()
        .py_1()
        .border_t_1()
        .border_color(rgb(HUD_EDGE))
        .bg(rgb(HUD_PANEL))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(move || ctrl.hud.with(field_status))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(HUD_GOLD)),
                )
                .child(
                    text(move || {
                        let (cities, seconds, attrition) = timeline.get();
                        timeline_label(cities, seconds, attrition)
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(capital_alerts(ctrl))
        .child(when(
            move || playing.get(),
            move || {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(quick_select_strip(ctrl, deck))
                    .child(group_controls(ctrl, deck, assigning))
            },
        ))
        .child(when(
            move || playing.get(),
            move || command_buttons(ctrl, deck),
        ))
}

fn timeline_label(
    (cities, limit): (usize, usize),
    seconds: u64,
    attrition: crate::match_state::AttritionCounts,
) -> String {
    use std::fmt::Write;
    let mut label = format!(
        "Cities {cities}/{limit}  |  {:02}:{:02}",
        seconds / 60,
        seconds % 60
    );
    if attrition.exposed > 0 || attrition.supplied > 0 {
        let _ = write!(
            label,
            "  |  Attrition: {} exposed / {} supplied",
            attrition.exposed, attrition.supplied
        );
    }
    label
}

fn capital_alerts(ctrl: Controller) -> impl IntoElement {
    when(
        move || {
            ctrl.hud
                .with(|h| h.winner.is_none() && !h.capital_notices.is_empty())
        },
        move || {
            text(move || ctrl.hud.with(|h| h.capital_notices.join("  |  ")))
                .text_sm()
                .text_color(rgb(HUD_GOLD))
        },
    )
}

fn field_status(h: &HudState) -> String {
    if let Some(winner) = &h.winner {
        return format!(
            "{}: {winner}",
            if h.player_won { "Victory" } else { "Defeat" }
        );
    }
    if h.combat == CombatControls::Targeting {
        return "Attack: click an enemy to focus fire, or ground to attack-move. Esc cancels."
            .into();
    }
    match h.command_mode {
        CommandMode::Garrison => {
            return "Garrison: click a friendly City Center with space. Esc cancels.".into();
        }
        CommandMode::Place(choice) => return placement_label(choice, h),
        CommandMode::Select | CommandMode::Attack => {}
    }
    if let Some(notice) = &h.city_notice {
        return notice.clone();
    }
    if h.hovered_rare.is_some() {
        return rare_status(h);
    }
    if let Some((unit, ticks, count)) = h.production {
        return format!(
            "{}  |  Training {}: {}s  |  {} in queue",
            h.selected_label,
            unit.era_label(h.age),
            u32::from(ticks).div_ceil(TICKS_PER_SECOND),
            count
        );
    }
    if let Some((kind, ticks)) = h.construction {
        return format!(
            "Building {}: {}s of work left",
            kind.spec().label,
            ticks.div_ceil(TICKS_PER_SECOND)
        );
    }
    match h.selected_count {
        0 => "Scout the map, research Civic at the Library, and found a second city.".into(),
        1 => h.selected_label.clone(),
        n => format!("{n} units selected"),
    }
}

fn rare_status(hud: &HudState) -> String {
    if let Some(kind) = hud.hovered_rare {
        let spec = kind.spec();
        let [first, second] = spec.income;
        return format!(
            "{}: +10 {first:?}, +10 {second:?}/30s | {}",
            spec.label,
            spec.discount.label()
        );
    }
    if hud.connected_rares.is_empty() {
        return "Rares: select a Merchant and right-click a blue marker".into();
    }
    let names: Vec<_> = hud
        .connected_rares
        .iter()
        .map(|kind| kind.spec().label)
        .collect();
    format!("Connected: {}", names.join(", "))
}

fn placement_label(choice: BuildChoice, hud: &HudState) -> String {
    let label = choice.label();
    let kind = choice.building_kind();
    if let Some((age, military)) = kind.military_requirement()
        && (hud.age < age || hud.tech.military < military)
    {
        return format!("{label} requires {} and Military {military}", age.label());
    }
    if kind == BuildingKind::City && hud.cities.0 >= hud.cities.1 {
        "City limit reached: research Civic".into()
    } else if kind == BuildingKind::Market && hud.tech.commerce == 0 {
        "Market requires Commerce 1".into()
    } else if kind.requires_builder() && !hud.can_build {
        format!("Select a Citizen before placing {label}")
    } else if kind.requires_builder() {
        format!("Placing {label}: green sites are valid; Esc to cancel")
    } else {
        format!("Placing: {label} (click in borders, Esc to cancel)")
    }
}

fn train_button(ctrl: Controller, kind: UnitKind) -> impl IntoElement {
    hud_button(
        text(move || ctrl.hud.with(|h| format!("+ {}", kind.era_label(h.age)))),
        false,
        move || ctrl.dispatch(Action::QueueTrain(kind)),
    )
}

fn command_buttons(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let context = computed(move || ctrl.hud.with(contextual_deck));
    dynamic(move || {
        let active = deck.get().unwrap_or_else(|| context.get());
        let mut tabs = view().flex_row().items_center().gap_1();
        for (mode, label) in [
            (Deck::Orders, "Orders"),
            (Deck::Build, "Build"),
            (Deck::Research, "Research"),
        ] {
            tabs = tabs.child(hud_button(text(label), active == mode, move || {
                deck.set(Some(mode));
                ctrl.dispatch(Action::Tactical(TacticalAction::Cancel));
            }));
        }
        let actions = match active {
            Deck::Orders => orders(ctrl, deck).into_element(),
            Deck::Build => build_row(ctrl).into_element(),
            Deck::Research => view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(tech_strip(ctrl))
                .child(hud_button(
                    text(move || ctrl.hud.with(age_button_label)),
                    true,
                    move || ctrl.dispatch(Action::AdvanceAge),
                ))
                .into_element(),
        };
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(tabs)
            .child(actions)
    })
}

fn contextual_deck(hud: &HudState) -> Deck {
    if hud.can_build {
        Deck::Build
    } else if hud.selected_building == Some(BuildingKind::Library) {
        Deck::Research
    } else {
        Deck::Orders
    }
}

fn build_row(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().items_center().gap_1();
    for kind in [
        BuildingKind::Farm,
        BuildingKind::Woodcutter,
        BuildingKind::Mine,
        BuildingKind::Barracks,
        BuildingKind::Stable,
        BuildingKind::SiegeFactory,
        BuildingKind::Watchtower,
        BuildingKind::Library,
        BuildingKind::City,
        BuildingKind::Market,
    ] {
        row = row.child(hud_button(text(kind.spec().label), false, move || {
            ctrl.dispatch(Action::StartBuild(BuildChoice::Building(kind)))
        }));
    }
    row = row.child(hud_button(text("Pyramids"), false, move || {
        ctrl.dispatch(Action::StartBuild(BuildChoice::Wonder(
            WonderKind::Pyramids,
        )))
    }));
    row.child(when(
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
    ))
}

fn orders(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let combat = computed(move || ctrl.hud.with(|h| h.combat));
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .child(when(
            move || combat.get() != CombatControls::Unavailable,
            move || {
                dynamic(move || {
                    hud_button(
                        text("Attack"),
                        combat.get() == CombatControls::Targeting,
                        move || arm_attack(ctrl, deck),
                    )
                })
            },
        ));
    row = row.child(garrison_controls(ctrl));
    row = row.child(tower_research_controls(ctrl));
    for kind in [
        UnitKind::Citizen,
        UnitKind::Scout,
        UnitKind::Hoplite,
        UnitKind::Slinger,
        UnitKind::Cavalry,
        UnitKind::Siege,
        UnitKind::SupplyWagon,
        UnitKind::Caravan,
        UnitKind::Merchant,
    ] {
        row = row.child(when(
            move || {
                ctrl.hud
                    .with(|h| h.selected_building.is_some_and(|b| b.can_train(kind)))
            },
            move || train_button(ctrl, kind),
        ));
    }
    row.child(
        text(move || ctrl.hud.with(order_hint))
            .text_xs()
            .text_color(rgb(TEXT_MUTED)),
    )
}

fn tower_research_controls(ctrl: Controller) -> impl IntoElement {
    when(
        move || ctrl.hud.with(|h| h.tower_research.is_some()),
        move || {
            dynamic(move || {
                let Some(research) = ctrl.hud.with(|h| h.tower_research) else {
                    return text("").into_element();
                };
                let label = text(allegiance_label(research));
                match research.allegiance {
                    AllegianceStatus::Available => hud_button(label, false, move || {
                        ctrl.dispatch(Action::Research(ResearchOrder::Allegiance {
                            tower: research.tower,
                        }))
                    })
                    .into_element(),
                    AllegianceStatus::Researching(_) | AllegianceStatus::Complete => {
                        label.text_xs().text_color(rgb(TEXT_MUTED)).into_element()
                    }
                }
            })
        },
    )
}

fn garrison_controls(ctrl: Controller) -> impl IntoElement {
    when(
        move || ctrl.hud.with(|h| h.garrison.is_some()),
        move || {
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    text(move || {
                        ctrl.hud.with(|h| {
                            h.garrison.map_or_else(String::new, |s| {
                                format!("Garrison {}/{}", s.occupied, s.capacity)
                            })
                        })
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED)),
                )
                .child(when(
                    move || {
                        ctrl.hud
                            .with(|h| h.garrison.is_some_and(|s| s.occupied > 0))
                    },
                    move || {
                        hud_button(text("Ungarrison"), false, move || {
                            ctrl.dispatch(Action::Tactical(TacticalAction::Ungarrison))
                        })
                    },
                ))
        },
    )
}

fn order_hint(h: &HudState) -> String {
    if let Some(attack) = h.selected_building.and_then(BuildingKind::attack_spec) {
        let hint = if h
            .tower_research
            .is_some_and(|research| research.damage == 0)
        {
            " Allegiance unlocks border attrition."
        } else {
            ""
        };
        return format!(
            "Fires on enemy troops within {} tiles.{hint}",
            attack.range / rise_core::FIXED_SCALE
        );
    }
    if h.hovered_rare.is_none()
        && (!h.connected_rares.is_empty() || h.selected_building == Some(BuildingKind::Market))
    {
        return rare_status(h);
    }
    match h.selected_building {
        Some(
            BuildingKind::City
            | BuildingKind::Barracks
            | BuildingKind::Stable
            | BuildingKind::SiegeFactory,
        ) => "Right-click ground to set a rally flag.",
        Some(BuildingKind::Library) => "Civic unlocks another city and extends your borders.",
        Some(BuildingKind::Farm | BuildingKind::Woodcutter) => "Click again to select a worker.",
        Some(
            BuildingKind::Mine
            | BuildingKind::Wonder
            | BuildingKind::Market
            | BuildingKind::Watchtower,
        ) => "Select a Citizen to construct buildings.",
        None if h.selected_count == 0 => "Drag to select units. WASD to pan; wheel to zoom.",
        None => "Right-click to move, work or attack.",
    }
    .into()
}
