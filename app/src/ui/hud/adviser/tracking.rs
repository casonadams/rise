use super::{HudState, QuickSelect, Step, path::Destination};
use crate::{
    game::{Action, CameraAction, Control, Controller, Panel},
    match_state::{BuildChoice, CommandMode},
    ui::{
        hud::{Deck, coach, economy, hud_button, queues, quick_select, research, wonders},
        style::{TEXT_GOLD, TEXT_MAIN, sprite},
    },
};
use nsh_core::prelude::*;
use rise_core::{
    MAX_TECH_LEVEL, WONDER_VICTORY_POINTS,
    sim::{CONTROL_CITIES, SCIENCE_LIBRARIES, TERRITORY_THRESHOLD, Victory},
};
use rise_render::{
    MapMode,
    art::{CommandIcon, Sprite},
};

impl Step {
    pub(in crate::ui::hud) fn icon(&self, h: &HudState) -> Sprite {
        match self.destination {
            Destination::Build(kind) | Destination::Select(QuickSelect::Building(kind)) => {
                h.architecture().building(kind)
            }
            Destination::Study(study) => study.icon(),
            Destination::Territory | Destination::Goals => Sprite::CHART,
            Destination::Stock(resource) => Sprite::resource(resource),
            Destination::Wonders => Sprite::MONUMENT,
            Destination::Queues => Sprite::HOURGLASS,
            Destination::Alert => Sprite::command(CommandIcon::Alert),
            Destination::Select(QuickSelect::Army | QuickSelect::Fleet | QuickSelect::Military) => {
                Sprite::BANNERS
            }
            Destination::Select(QuickSelect::Unit(kind)) => Sprite::unit(kind, h.age),
            Destination::Select(QuickSelect::IdleCitizen) => Sprite::POPULATION,
            Destination::Select(QuickSelect::Entity(id)) if h.catalog.explorer == Some(id) => {
                Sprite::unit(rise_core::UnitKind::Scout, h.age)
            }
            Destination::Select(QuickSelect::Entity(_)) => Sprite::DISCOVERY,
        }
    }
}

pub(in crate::ui::hud) fn route(ctrl: Controller, deck: Signal<Option<Deck>>, action: Destination) {
    match action {
        Destination::Select(target) => quick_select(ctrl, deck, target),
        Destination::Study(_) => research::open(ctrl),
        Destination::Queues => queues::open(ctrl),
        Destination::Goals => ctrl.dispatch(Action::Session(Control::Panel(Panel::Standings))),
        Destination::Wonders => wonders::open(ctrl),
        Destination::Stock(resource) => economy::open(ctrl, resource),
        Destination::Alert => ctrl.dispatch(Action::Camera(CameraAction::FocusAlert)),
        Destination::Territory => {
            ctrl.dispatch(Action::Camera(CameraAction::Map(MapMode::Territory)))
        }
        Destination::Build(kind) => {
            deck.set(None);
            if kind.requires_builder()
                && ctrl
                    .hud
                    .with_untracked(|h| h.selection.idle_builders == 0 && h.idle_citizens > 0)
            {
                ctrl.dispatch(Action::QuickSelect(QuickSelect::IdleCitizen));
            }
            ctrl.dispatch(Action::Camera(CameraAction::FocusSite(kind)));
            ctrl.dispatch(Action::StartBuild(BuildChoice::Building(kind)));
        }
    }
}

pub(in crate::ui::hud) fn follow(ctrl: Controller, path: Victory) -> impl IntoElement {
    dynamic(move || {
        let pinned = ctrl.objective.get() == Some(path);
        if !pinned && ctrl.hud.with(|h| h.standings.reached(path)) {
            return text("Reached")
                .text_sm()
                .text_color(rgb(0x96dcb9))
                .into_element();
        }
        hud_button(
            text(if pinned { "Unpin" } else { "Track" }),
            pinned,
            move || {
                ctrl.objective.set((!pinned).then_some(path));
                if !pinned {
                    ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield)));
                }
            },
        )
        .into_element()
    })
}

fn progress(h: &HudState, goal: Victory) -> String {
    let label = goal.label();
    if window().width.0 < 780. || window().height.0 < 590. {
        return format!("{label}  ›");
    }
    let status = match goal {
        Victory::Science => format!(
            "{} / {MAX_TECH_LEVEL}  ·  {} / {SCIENCE_LIBRARIES} libraries",
            h.tech.science, h.standings.libraries
        ),
        Victory::Territory => format!(
            "{} / {CONTROL_CITIES} cities  ·  {}% / {TERRITORY_THRESHOLD}%",
            h.standings.cities, h.standings.territory
        ),
        Victory::Wonders => format!("{} / {WONDER_VICTORY_POINTS} points", h.wonder_points),
        Victory::Conquest if h.selection.rivals == 1 => "1 rival left".into(),
        Victory::Conquest => format!("{} rivals left", h.selection.rivals),
        Victory::Prestige => return h.standings.score.clone().unwrap_or_else(|| label.into()),
        Victory::Mission => return label.into(),
    };
    format!("{label}  ·  {status}  ›")
}

pub(in crate::ui::hud) fn tracker(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    goal: Victory,
) -> impl IntoElement {
    let focus = computed(move || {
        ctrl.hud.with(|h| {
            if h.standings.alert.is_some()
                || h.standings.defeated
                || h.winner.is_some()
                || h.map.expanded()
                || h.command_mode != CommandMode::Select
            {
                return None;
            }
            let step = Step::suggest(h, Some(goal));
            Some((step.icon(h), step))
        })
    });
    dynamic(move || {
        let Some((icon, step)) = focus.get() else {
            return view().absolute().into_element();
        };
        let action = step.destination;
        let body = view()
            .flex_row()
            .items_center()
            .flex_1()
            .gap_2()
            .p_2()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x174449)))
            .on_press(move || route(ctrl, deck, action))
            .child(sprite(icon, 34.))
            .child(
                view()
                    .flex_1()
                    .gap_1()
                    .child(
                        text(move || ctrl.hud.with(|h| progress(h, goal)))
                            .text_xs()
                            .text_color(rgb(TEXT_GOLD)),
                    )
                    .child(
                        text(step.title)
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT_MAIN)),
                    ),
            );
        coach::callout(ctrl, body, move || ctrl.objective.set(None)).into_element()
    })
}
