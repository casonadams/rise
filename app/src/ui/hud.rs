use nsh_core::prelude::*;
use rise_core::{
    Age, BuildingKind, ResearchProject, TICKS_PER_SECOND, TechLevels, TechTrack, UnitKind,
    WonderKind,
};
use rise_render::SelectRect;

use crate::game::{Action, Controller};
use crate::match_state::{BuildChoice, HudState};
use crate::ui::style::{TEXT_MAIN, TEXT_MUTED, pressable, stat_pill};

const HUD_PANEL: u32 = 0x24231e;
const HUD_CONTROL: u32 = 0x39372d;
const HUD_EDGE: u32 = 0x746348;
const HUD_GOLD: u32 = 0xe7cc8f;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deck {
    Orders,
    Build,
    Research,
}

pub(crate) fn screen(ctrl: Controller) -> impl IntoElement {
    let deck = signal(None);
    view()
        .flex_1()
        .child(top_bar(ctrl))
        .child(battlefield(ctrl, deck))
        .child(bottom_bar(ctrl, deck))
}

fn hud_button(label: Text, active: bool, on_press: impl Fn() + 'static) -> impl IntoElement {
    let surface = view()
        .px_2()
        .py_1()
        .rounded_xs()
        .border_1()
        .border_color(rgb(if active { HUD_GOLD } else { HUD_EDGE }))
        .bg(rgb(HUD_CONTROL));
    pressable(
        surface,
        label,
        if active { HUD_GOLD } else { TEXT_MAIN },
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

fn resource_strip(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .child(stat_pill("Food", move || {
            ctrl.hud.with(|h| h.resources.food.to_string())
        }))
        .child(stat_pill("Timber", move || {
            ctrl.hud.with(|h| h.resources.timber.to_string())
        }))
        .child(stat_pill("Metal", move || {
            ctrl.hud.with(|h| h.resources.metal.to_string())
        }))
        .child(stat_pill("Wealth", move || {
            ctrl.hud.with(|h| h.resources.wealth.to_string())
        }))
        .child(stat_pill("Knowledge", move || {
            ctrl.hud.with(|h| h.resources.knowledge.to_string())
        }))
        .child(stat_pill("Oil", move || {
            ctrl.hud.with(|h| h.resources.oil.to_string())
        }))
        .child(stat_pill("Pop", move || {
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
            move || ctrl.dispatch(Action::Research(track)),
        ));
    }
    row
}

fn battlefield(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    native("rise.viewport")
        .flex_1()
        .on_native_event(move |e: &NativeEvent| match &*e.name {
            "click" => {
                let x = e.data["x"].as_f64().unwrap_or(0.0) as f32;
                let y = e.data["y"].as_f64().unwrap_or(0.0) as f32;
                let button = e.data["button"].as_u64().unwrap_or(0) as u8;
                if button == 0 {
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
                deck.set(None);
                ctrl.dispatch(Action::BoxSelect(parse_rect(e)));
            }
            "cancel" => ctrl.dispatch(Action::CancelMode),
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

fn parse_rect(e: &NativeEvent) -> SelectRect {
    SelectRect {
        x0: e.data["x0"].as_f64().unwrap_or(0.0) as f32,
        y0: e.data["y0"].as_f64().unwrap_or(0.0) as f32,
        x1: e.data["x1"].as_f64().unwrap_or(0.0) as f32,
        y1: e.data["y1"].as_f64().unwrap_or(0.0) as f32,
    }
}

fn bottom_bar(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let timeline = computed(move || {
        ctrl.hud
            .with(|h| (h.cities, h.tick / u64::from(TICKS_PER_SECOND)))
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
                        let ((cities, limit), seconds) = timeline.get();
                        format!(
                            "Cities {cities}/{limit}  |  {:02}:{:02}",
                            seconds / 60,
                            seconds % 60
                        )
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(when(
            move || ctrl.hud.with(|h| h.winner.is_none()),
            move || command_buttons(ctrl, deck),
        ))
}

fn field_status(h: &HudState) -> String {
    if let Some(winner) = &h.winner {
        return format!(
            "{}: {winner}",
            if h.player_won { "Victory" } else { "Defeat" }
        );
    }
    if let Some(choice) = h.build_mode {
        return placement_label(choice, h);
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
    if kind == BuildingKind::City && hud.cities.0 >= hud.cities.1 {
        "City limit reached: research Civic".into()
    } else if kind == BuildingKind::Market && hud.tech.commerce == 0 {
        "Market requires Commerce 1".into()
    } else if kind.requires_builder() {
        format!("Placing {label}: select a Citizen first; green sites are valid")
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
    let library_selected = computed(move || {
        ctrl.hud
            .with(|h| h.selected_building == Some(BuildingKind::Library))
    });
    dynamic(move || {
        let active = deck.get().unwrap_or_else(|| {
            if library_selected.get() {
                Deck::Research
            } else {
                Deck::Orders
            }
        });
        let mut tabs = view().flex_row().items_center().gap_1();
        for (mode, label) in [
            (Deck::Orders, "Orders"),
            (Deck::Build, "Build"),
            (Deck::Research, "Research"),
        ] {
            tabs = tabs.child(hud_button(text(label), active == mode, move || {
                deck.set(Some(mode));
                ctrl.dispatch(Action::CancelMode);
            }));
        }
        let actions = match active {
            Deck::Orders => orders(ctrl).into_element(),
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

fn build_row(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().items_center().gap_1();
    for kind in [
        BuildingKind::Farm,
        BuildingKind::Woodcutter,
        BuildingKind::Mine,
        BuildingKind::Barracks,
        BuildingKind::Library,
        BuildingKind::City,
        BuildingKind::Market,
    ] {
        row = row.child(hud_button(text(kind.spec().label), false, move || {
            ctrl.dispatch(Action::StartBuild(BuildChoice::Building(kind)))
        }));
    }
    row.child(hud_button(text("Pyramids"), false, move || {
        ctrl.dispatch(Action::StartBuild(BuildChoice::Wonder(
            WonderKind::Pyramids,
        )))
    }))
}

fn orders(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().items_center().gap_1();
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

fn order_hint(h: &HudState) -> String {
    if h.hovered_rare.is_none()
        && (!h.connected_rares.is_empty() || h.selected_building == Some(BuildingKind::Market))
    {
        return rare_status(h);
    }
    match h.selected_building {
        Some(BuildingKind::City | BuildingKind::Barracks) => {
            "Right-click ground to set a rally flag."
        }
        Some(BuildingKind::Library) => "Civic unlocks another city and extends your borders.",
        Some(BuildingKind::Farm | BuildingKind::Woodcutter) => "Click again to select a worker.",
        Some(BuildingKind::Mine | BuildingKind::Wonder | BuildingKind::Market) => {
            "Choose Build to expand your town."
        }
        None if h.selected_count == 0 => "Drag to select units. WASD to pan; wheel to zoom.",
        None => "Right-click to move, work or attack. Use Build to place a structure.",
    }
    .into()
}
