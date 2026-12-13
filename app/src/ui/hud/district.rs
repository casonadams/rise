use super::{Deck, HudState, hud_button};
use crate::game::{Action, Controller, TacticalAction};
use crate::ui::style::TEXT_MUTED;
use nsh_core::prelude::*;
use rise_core::sim::{DistrictEffect, INCOME_SECONDS};

pub(super) fn controls(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let focus = computed(move || {
        ctrl.hud
            .with(|h| (h.selection.slots, h.selection.district, h.idle_citizens > 0))
    });
    dynamic(move || {
        let (jobs, effect, idle) = focus.get();
        let mut row = view().flex_row().flex_wrap().items_center().gap_1();
        if let Some((site, slots)) = jobs {
            row = row.child(
                text(format!("{}/{} jobs filled", slots.assigned, slots.capacity))
                    .text_sm()
                    .text_color(rgb(TEXT_MUTED)),
            );
            if slots.available() > 0 && idle {
                row = row.child(hud_button(
                    text("+ Assign idle Citizen"),
                    false,
                    move || {
                        ctrl.dispatch(Action::Tactical(TacticalAction::Staff(
                            rise_core::Staffing::Fill(site),
                        )))
                    },
                ));
            } else if slots.available() > 0 {
                row = row.child(
                    text("No idle Citizens")
                        .text_sm()
                        .text_color(rgb(TEXT_MUTED)),
                );
            }
            if slots.assigned > 0 {
                row = row.child(hud_button(text("− Release Citizen"), false, move || {
                    ctrl.dispatch(Action::Tactical(TacticalAction::Staff(
                        rise_core::Staffing::Release(site),
                    )))
                }));
            }
        }
        if let Some(id) = effect.and_then(DistrictEffect::owned_city) {
            row = row.child(hud_button(text("Go to city  ›"), false, move || {
                deck.set(None);
                ctrl.dispatch(Action::QuickSelect(super::QuickSelect::Entity(id)));
            }));
        }
        row
    })
}

pub(super) fn hint(h: &HudState, effect: DistrictEffect) -> String {
    let spec = effect.improvement;
    let trade = spec.workplace.spec().label;
    let enhancement = spec.building.spec().label;
    let output = effect.output;
    let resource = output.kind.label();
    if effect.city.is_none() {
        return format!(
            "This site produces {resource} outside a city. A new {enhancement} cannot boost it."
        );
    }
    match effect.control {
        None => return format!("Recapture the linked city to restore its {enhancement} bonus."),
        Some(
            rise_core::sim::CityStatus::Breached | rise_core::sim::CityStatus::Occupied { .. },
        ) => return format!("Regain control of the city to restore its {enhancement} bonus."),
        Some(rise_core::sim::CityStatus::Secure) => {}
    }
    if effect.producers == 0 {
        if spec.workplace.worker_resource().is_some() {
            return format!("Assign Citizens to a nearby {trade} to produce {resource}.");
        }
        return format!("Build a {trade} in this district to produce {resource}.");
    }
    if h.income[output.kind as usize].capped {
        if h.tech.commerce == rise_core::MAX_TECH_LEVEL {
            return format!(
                "{resource} reached its maximum rate. Sell surplus at a Market or reassign Citizens."
            );
        }
        return format!(
            "{resource} reached the Commerce Cap. Research Commerce at a Library to raise the limit."
        );
    }
    if effect.active {
        return format!(
            "{trade} output  ·  {} → {} {resource} per {INCOME_SECONDS}s before the national cap.",
            output.baseline, output.enhanced
        );
    }
    if h.selected_building == Some(spec.building) {
        return format!("Restore control of the linked city to reactivate this {enhancement}.");
    }
    format!(
        "A working {enhancement} raises district output from {} to {} {resource} per {INCOME_SECONDS}s before the cap.",
        output.baseline, output.enhanced
    )
}

#[cfg(test)]
mod tests {
    use crate::{
        match_state::{MatchState, QuickSelect},
        skirmish::SoloSetup,
    };
    use rise_core::{BuildingKind, FactionId, MAX_TECH_LEVEL, Nation, ResourceKind};

    fn farm() -> MatchState {
        let mut state = MatchState::skirmish(14, "Player", SoloSetup::new(Nation::Rome));
        state.quick_select(QuickSelect::Building(BuildingKind::Farm));
        state
    }

    #[test]
    fn a_lost_center_keeps_its_address_but_cannot_be_selected() {
        let mut state = farm();
        let city = state.hud().selection.district.unwrap().city.unwrap();
        state.world.buildings.get_mut(&city).unwrap().owner = FactionId(1);
        let hud = state.hud();
        assert_eq!(hud.selection.district.unwrap().city, Some(city));
        assert_eq!(hud.selection.district.unwrap().owned_city(), None);
        assert!(super::super::order_hint(&hud).contains("Recapture"));
    }

    #[test]
    fn a_full_treasury_rate_only_suggests_an_available_upgrade() {
        let mut hud = farm().hud();
        hud.income[ResourceKind::Food as usize].capped = true;
        for (level, suggestion) in [
            (MAX_TECH_LEVEL - 1, "Research Commerce"),
            (MAX_TECH_LEVEL, "reassign"),
        ] {
            hud.tech.commerce = level;
            assert!(super::super::order_hint(&hud).contains(suggestion));
        }
    }
}
