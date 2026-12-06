use nsh_core::prelude::*;
use rise_core::{
    Age, BuildingKind, ResearchProject, TICKS_PER_SECOND, TechLevels, TechTrack, UnitKind,
    WonderKind,
};
use rise_render::SelectRect;

use crate::game::{Action, Controller};
use crate::match_state::{BuildChoice, HudState};
use crate::ui::style::{
    BG_PANEL, BG_SECONDARY, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button, stat_pill, text_button,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Deck {
    Orders,
    Build,
    Research,
}

pub(crate) fn screen(ctrl: Controller) -> impl IntoElement {
    let deck = signal(Deck::Orders);
    view()
        .flex_1()
        .child(top_bar(ctrl))
        .child(battlefield(ctrl, deck))
        .child(bottom_bar(ctrl, deck))
}

fn top_bar(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px_4()
        .py_2()
        .bg(rgb(BG_PANEL))
        .child(resource_strip(ctrl))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(move || {
                        let code = ctrl
                            .room_code
                            .get()
                            .map(|c| format!("Room {c}  |  "))
                            .unwrap_or_default();
                        format!("{code}{}", ctrl.hud.get().age.label())
                    })
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(TEXT_GOLD)),
                )
                .child(button("Menu", false, move || {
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
        .items_center()
        .gap_2()
        .child(stat_pill("Food", move || {
            ctrl.hud.get().resources.food.to_string()
        }))
        .child(stat_pill("Timber", move || {
            ctrl.hud.get().resources.timber.to_string()
        }))
        .child(stat_pill("Metal", move || {
            ctrl.hud.get().resources.metal.to_string()
        }))
        .child(stat_pill("Wealth", move || {
            ctrl.hud.get().resources.wealth.to_string()
        }))
        .child(stat_pill("Know", move || {
            ctrl.hud.get().resources.knowledge.to_string()
        }))
        .child(stat_pill("Pop", move || {
            let h = ctrl.hud.get();
            format!("{}/{}", h.pop_used, h.pop_cap)
        }))
        .child(stat_pill("WP", move || {
            ctrl.hud.get().wonder_points.to_string()
        }))
}

fn tech_strip(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().items_center().gap_1();
    for track in TechTrack::ALL {
        row = row.child(
            view()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(rgb(BG_SECONDARY))
                .active(|s| s.opacity(0.75))
                .on_press(move || ctrl.dispatch(Action::Research(track)))
                .child(
                    text(move || {
                        let hud = ctrl.hud.get();
                        let label = track.short_label();
                        let level = hud.tech.level(track);
                        match research_status(&hud, ResearchProject::Technology(track)) {
                            Some(status) => format!("{label} {level} ({status})"),
                            None => format!("{label} {level}"),
                        }
                    })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT_MAIN)),
                ),
        );
    }
    row
}

fn battlefield(ctrl: Controller, deck: Signal<Deck>) -> impl IntoElement {
    native("rise.viewport")
        .flex_1()
        .on_native_event(move |e: &NativeEvent| match &*e.name {
            "click" => {
                let x = e.data["x"].as_f64().unwrap_or(0.0) as f32;
                let y = e.data["y"].as_f64().unwrap_or(0.0) as f32;
                let button = e.data["button"].as_u64().unwrap_or(0) as u8;
                if button == 0 {
                    deck.set(Deck::Orders);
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
                deck.set(Deck::Orders);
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

fn bottom_bar(ctrl: Controller, deck: Signal<Deck>) -> impl IntoElement {
    view()
        .gap_2()
        .px_4()
        .py_2()
        .bg(rgb(BG_PANEL))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || ctrl.hud.with(field_status))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(
                    text(move || {
                        ctrl.hud
                            .with(|h| format!("Cities: {}/{}", h.cities.0, h.cities.1))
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
        0 => "Objective: capture the rival cities. Select your City to train a Citizen.".into(),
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
    text_button(
        text(move || format!("+ {}", kind.era_label(ctrl.hud.get().age))),
        false,
        move || ctrl.dispatch(Action::QueueTrain(kind)),
    )
}

fn command_buttons(ctrl: Controller, deck: Signal<Deck>) -> impl IntoElement {
    dynamic(move || {
        let active = deck.get();
        let mut tabs = view().flex_row().items_center().gap_1();
        for (mode, label) in [
            (Deck::Orders, "Orders"),
            (Deck::Build, "Build"),
            (Deck::Research, "Research"),
        ] {
            tabs = tabs.child(button(label, active == mode, move || {
                deck.set(mode);
                ctrl.dispatch(Action::CancelMode);
            }));
        }
        let actions = match active {
            Deck::Orders => orders(ctrl).into_element(),
            Deck::Build => build_row(ctrl).into_element(),
            Deck::Research => view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(tech_strip(ctrl))
                .child(text_button(
                    text(move || ctrl.hud.with(age_button_label)),
                    true,
                    move || ctrl.dispatch(Action::AdvanceAge),
                ))
                .into_element(),
        };
        view()
            .flex_row()
            .items_center()
            .gap_4()
            .child(tabs)
            .child(actions)
    })
}

fn build_row(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().items_center().gap_1();
    for kind in [
        BuildingKind::Farm,
        BuildingKind::Woodcutter,
        BuildingKind::Mine,
        BuildingKind::Barracks,
        BuildingKind::Library,
        BuildingKind::City,
        BuildingKind::Market,
    ] {
        row = row.child(button(kind.spec().label, false, move || {
            ctrl.dispatch(Action::StartBuild(BuildChoice::Building(kind)))
        }));
    }
    row.child(button("Pyramids", false, move || {
        ctrl.dispatch(Action::StartBuild(BuildChoice::Wonder(
            WonderKind::Pyramids,
        )))
    }))
}

fn orders(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().items_center().gap_1();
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
        Some(BuildingKind::Library) => "Open Research to improve your nation or advance an age.",
        Some(BuildingKind::Farm | BuildingKind::Woodcutter) => "Click again to select a worker.",
        Some(BuildingKind::Mine | BuildingKind::Wonder | BuildingKind::Market) => {
            "Choose Build to expand your town."
        }
        None if h.selected_count == 0 => "Drag to select units. WASD to pan; wheel to zoom.",
        None => "Right-click to move, work or attack. Use Build to place a structure.",
    }
    .into()
}
