use super::hud_button;
use crate::game::{Action, Controller, TacticalAction};
use crate::match_state::{CommandMode, HudState, ProductionAction};
use nsh_core::prelude::*;
use rise_core::{BuildingKind, ProductionOrder, sim::RallyJob};

pub(super) fn rally_prompt(kind: Option<BuildingKind>) -> &'static str {
    if kind == Some(BuildingKind::City) {
        "Choose a destination, vacant workplace or deposit for new citizens. Esc cancels."
    } else if kind == Some(BuildingKind::Harbor) {
        "Choose water for new ships. Esc cancels."
    } else {
        "Choose a rally point for new recruits. Esc cancels."
    }
}

pub(super) fn hint(h: &HudState) -> Option<String> {
    let state = h.selection.producer?;
    let mut parts = Vec::new();
    if let Some(kind) = state.repeat {
        let label = kind.spec_in(h.age).label;
        let status = if h.production.is_some() {
            "Repeating"
        } else {
            "Waiting to repeat"
        };
        parts.push(format!("{status} {label}"));
    }
    if let Some(goal) = state.rally {
        let (x, y) = goal.to_tile();
        parts.push(match state.job {
            Some(RallyJob::Work(_, kind)) => format!(
                "New citizens fill open jobs at the {} ({x}, {y})",
                kind.spec().label
            ),
            Some(RallyJob::Gather(_, kind)) => {
                format!("New citizens gather {} ({x}, {y})", kind.label())
            }
            None => format!("Rally point ({x}, {y})"),
        });
    }
    (!parts.is_empty()).then(|| parts.join("   ·   "))
}

pub(super) fn controls(ctrl: Controller) -> impl IntoElement {
    let settings = computed(move || {
        ctrl.hud.with(|h| {
            (
                h.selection.producer,
                h.production.map(|p| p.0),
                h.age,
                h.command_mode == CommandMode::Rally,
            )
        })
    });
    dynamic(move || {
        let (state, front, age, placing) = settings.get();
        let Some(state) = state else {
            return view().absolute().into_element();
        };
        let dispatch =
            move |action| ctrl.dispatch(Action::Tactical(TacticalAction::Production(action)));
        let mut row = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_1()
            .child(hud_button(text("Rally"), placing, move || {
                dispatch(ProductionAction::Rally)
            }));
        if state.rally.is_some() {
            row = row.child(hud_button(text("Clear flag"), false, move || {
                dispatch(ProductionAction::Configure(ProductionOrder::ClearRally))
            }));
        }
        if let Some(kind) = state.repeat.or(front) {
            let label = kind.spec_in(age).label;
            let (name, action) = if state.repeat.is_some() {
                ("Stop repeat".into(), ProductionOrder::FinishQueue)
            } else {
                (format!("Repeat {label}"), ProductionOrder::Repeat(kind))
            };
            row = row.child(hud_button(text(name), state.repeat.is_some(), move || {
                dispatch(ProductionAction::Configure(action))
            }));
        }
        if front.is_some() {
            row = row.child(hud_button(text("Cancel last"), false, move || {
                dispatch(ProductionAction::CancelLast)
            }));
        }
        row.into_element()
    })
}
