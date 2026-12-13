use super::{HUD_EDGE, HUD_PANEL, TEXT_GOLD, TEXT_MUTED, economy, hud_button, maneuvers};
use crate::game::{Action, CameraAction, Controller};
use nsh_core::prelude::*;
use rise_render::{MapMode, overview::RouteMap};
mod routes;
const TRADE: MapMode = MapMode::Trade(RouteMap::Network);
pub(super) fn open_trade(ctrl: Controller) {
    switch(ctrl, TRADE);
}

fn switch(ctrl: Controller, mode: MapMode) {
    ctrl.dispatch(Action::Camera(CameraAction::Map(mode)));
}

pub(super) fn shortcut(ctrl: Controller, key: &str) {
    let mode = ctrl.hud.with(|h| h.map);
    match key {
        "L" => super::research::open(ctrl),
        "Shift+T" => open_trade(ctrl),
        "Shift+P" if !mode.expanded() => super::queues::open(ctrl),
        "y" => super::council::open(ctrl),
        "o" if !mode.expanded() => {
            if let Some(id) = ctrl.hud.with(|h| h.selection.city.as_ref().map(|p| p.0)) {
                super::cities::open(ctrl, id);
            }
        }
        "b" => economy::open(ctrl, rise_core::ResourceKind::Food),
        "i" if !mode.expanded() => ctrl.dispatch(Action::Tactical(super::TacticalAction::TownBell)),
        "g" if mode.expanded() => switch(ctrl, MapMode::Inset),
        "g" => switch(ctrl, MapMode::Territory),
        "t" if mode.expanded() => switch(ctrl, MapMode::Territory),
        "t" => super::diplomacy::open(ctrl),
        "r" if mode.expanded() => switch(ctrl, MapMode::Resources),
        _ if !mode.expanded() => maneuvers::shortcut(ctrl, key),
        _ => {}
    }
}

pub(super) fn labels(ctrl: Controller) {
    use rise_render::sites::SiteLabels;
    let mode = if ctrl.hud.with(|h| h.labels != SiteLabels::Hidden) {
        SiteLabels::Hidden
    } else if ctrl.screen.get() == crate::game::Screen::Replay {
        SiteLabels::Inspect
    } else {
        SiteLabels::Manage
    };
    ctrl.dispatch(Action::Camera(CameraAction::Labels(mode)));
}

pub(super) fn label_button(ctrl: Controller) -> impl IntoElement {
    let visible = computed(move || {
        ctrl.hud
            .with(|h| h.labels != rise_render::sites::SiteLabels::Hidden)
    });
    dynamic(move || {
        hud_button(
            text(|| {
                if window().width.0 >= 1080. {
                    "Labels  Tab"
                } else {
                    "Labels"
                }
            }),
            visible.get(),
            move || labels(ctrl),
        )
    })
}

pub(super) fn toggle(ctrl: Controller) -> impl IntoElement {
    hud_button(
        text(|| {
            if window().width.0 >= 860. {
                "Map  G"
            } else {
                "Map"
            }
        }),
        false,
        move || switch(ctrl, MapMode::Territory),
    )
}

pub(super) fn tools(ctrl: Controller) -> impl IntoElement {
    let mode = computed(move || ctrl.hud.with(|h| h.map));
    view()
        .gap_1()
        .p_2()
        .border_t_1()
        .border_color(rgb(HUD_EDGE))
        .bg(rgb(HUD_PANEL))
        .child(dynamic(move || navigation(ctrl, mode.get())))
        .child(when(
            move || matches!(mode.get(), MapMode::Trade(_)),
            move || routes::planner(ctrl),
        ))
        .child(when(
            move || !matches!(mode.get(), MapMode::Trade(_)),
            move || super::requests::tools(ctrl),
        ))
        .child(when(
            move || !matches!(mode.get(), MapMode::Trade(_)),
            move || {
                text(move || ctrl.hud.with(map_action))
                    .text_center()
                    .text_size(px(13.))
                    .text_color(rgb(TEXT_GOLD))
            },
        ))
        .child(when(
            move || window().height.0 > 530. && window().width.0 > 650.,
            move || {
                text(move || legend(mode.get()))
                    .text_center()
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED))
            },
        ))
}

fn navigation(ctrl: Controller, mode: MapMode) -> View {
    let wide = window().width.0 > 760.;
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap_1();
    let active = if matches!(mode, MapMode::Trade(_)) {
        TRADE
    } else {
        mode
    };
    for (option, label, key) in [
        (MapMode::Territory, "Territory", "T"),
        (MapMode::Resources, "Resources", "R"),
        (TRADE, "Routes", "Shift+T"),
        (MapMode::Inset, "Close", "G"),
    ] {
        let title = if wide {
            format!("{label}  {key}")
        } else {
            label.to_owned()
        };
        row = row.child(hud_button(text(title), active == option, move || {
            switch(ctrl, option)
        }));
    }
    row
}

fn legend(mode: MapMode) -> &'static str {
    match mode {
        MapMode::Request(_) => "Only teammates see requests. Click Territory to cancel.",
        MapMode::Territory => {
            "Stars mark capitals. Amber marks contested ground. The white outline shows your view."
        }
        MapMode::Resources => {
            "Double rings mark ruins. Send a scout for a gold cache, then hold the site for income."
        }
        MapMode::Trade(_) => {
            "Routes start earning after a round trip. The Commerce Cap applies to regular income."
        }
        MapMode::Inset => "",
    }
}

fn map_action(h: &crate::match_state::HudState) -> String {
    use crate::match_state::{Assignment, CommandMode};
    if let MapMode::Request(kind) = h.map {
        return super::requests::instruction(kind);
    }
    match h.command_mode {
        CommandMode::Flight(service) => {
            if let Some(info) = &h.inspection {
                return format!("{}  ·  {}", info.title, info.detail);
            }
            format!(
                "{}  ·  Select a destination inside the gold circle.",
                service.label()
            )
        }
        CommandMode::Rally => "Select a rally point.".into(),
        CommandMode::Attack => "Select an attack destination.".into(),
        CommandMode::Waypoint => "Choose the next stop on this route.".into(),
        CommandMode::Target(Assignment::Patrol) => "Choose the far end of your patrol.".into(),
        CommandMode::Select
        | CommandMode::Garrison
        | CommandMode::Place(_)
        | CommandMode::Target(Assignment::Repair | Assignment::Escort) => {
            if h.selected_count == 0 {
                "Tap the map to visit a location. Drag to pan.".to_owned()
            } else if window().width.0 < 550. {
                format!("{}  ·  Hold to order. Tap to visit.", h.selected_label)
            } else {
                format!(
                    "{}  ·  Right-click or hold to give orders. Click to visit.",
                    h.selected_label
                )
            }
        }
    }
}
