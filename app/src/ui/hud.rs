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

pub(crate) fn screen(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_1()
        .child(top_bar(ctrl))
        .child(battlefield(ctrl))
        .child(bottom_bar(ctrl))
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
                .child(tech_strip(ctrl))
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
                .child(text_button(
                    text(move || age_button_label(&ctrl.hud.get())),
                    true,
                    move || {
                        ctrl.dispatch(Action::AdvanceAge);
                    },
                ))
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

fn battlefield(ctrl: Controller) -> impl IntoElement {
    native("rise.viewport")
        .flex_1()
        .on_native_event(move |e: &NativeEvent| match &*e.name {
            "click" => {
                let x = e.data["x"].as_f64().unwrap_or(0.0) as f32;
                let y = e.data["y"].as_f64().unwrap_or(0.0) as f32;
                let button = e.data["button"].as_u64().unwrap_or(0) as u8;
                ctrl.dispatch(Action::Click { x, y, button });
            }
            "hover" => {
                let x = e.data["x"].as_f64().unwrap_or(0.0) as f32;
                let y = e.data["y"].as_f64().unwrap_or(0.0) as f32;
                ctrl.dispatch(Action::Hover { x, y });
            }
            "box_preview" => ctrl.dispatch(Action::BoxPreview(parse_rect(e))),
            "box_select" => ctrl.dispatch(Action::BoxSelect(parse_rect(e))),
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

fn bottom_bar(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px_4()
        .py_2()
        .bg(rgb(BG_PANEL))
        .child(
            view()
                .gap_1()
                .child(
                    text(move || {
                        let h = ctrl.hud.get();
                        if let Some(winner) = h.winner {
                            format!("Victory: {winner}")
                        } else if let Some(choice) = h.build_mode {
                            placement_label(choice, &h)
                        } else if let Some((kind, ticks)) = h.construction {
                            format!(
                                "{} site: {}s of work left",
                                kind.spec().label,
                                ticks.div_ceil(TICKS_PER_SECOND)
                            )
                        } else {
                            format!("Selected: {} ({})", h.selected_label, h.selected_count)
                        }
                    })
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT_MAIN)),
                )
                .child(
                    text("Drag: box-select | Right-click: order/rally | WASD: pan | Wheel: zoom")
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                )
                .child(
                    text(move || {
                        let (built, limit) = ctrl.hud.get().cities;
                        format!("Cities: {built}/{limit}")
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(command_buttons(ctrl))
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

fn command_buttons(ctrl: Controller) -> impl IntoElement {
    let mut units = view().flex_row().gap_2();
    for kind in [
        UnitKind::Citizen,
        UnitKind::Scout,
        UnitKind::Hoplite,
        UnitKind::Slinger,
        UnitKind::Cavalry,
        UnitKind::Siege,
        UnitKind::SupplyWagon,
        UnitKind::Caravan,
    ] {
        units = units.child(train_button(ctrl, kind));
    }
    let mut buildings = view().flex_row().gap_2();
    for (label, choice) in [
        ("Build City", BuildChoice::Building(BuildingKind::City)),
        ("Build Market", BuildChoice::Building(BuildingKind::Market)),
        ("Build Farm", BuildChoice::Building(BuildingKind::Farm)),
        (
            "Build Barracks",
            BuildChoice::Building(BuildingKind::Barracks),
        ),
        (
            "Build Library",
            BuildChoice::Building(BuildingKind::Library),
        ),
        ("Build Pyramids", BuildChoice::Wonder(WonderKind::Pyramids)),
    ] {
        buildings = buildings.child(button(label, false, move || {
            ctrl.dispatch(Action::StartBuild(choice))
        }));
    }
    view().gap_1().child(units).child(buildings)
}
