use super::{HUD_CONTROL, HUD_GOLD, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, hud_button};
use crate::{
    game::{Action, CameraAction, Controller, TacticalAction},
    match_state::requests::MapCall,
};
use nsh_core::prelude::*;
use rise_core::sim::RequestKind;
use rise_render::MapMode;

fn launch(ctrl: Controller, kind: RequestKind) {
    ctrl.dispatch(Action::Camera(CameraAction::Map(MapMode::Request(kind))));
}

pub(super) fn tools(ctrl: Controller) -> impl IntoElement {
    let status = computed(move || ctrl.hud.with(|h| (h.standings.calls.clone(), h.map)));
    dynamic(move || {
        let (Some(calls), mode) = status.get() else {
            return view();
        };
        let mut bar = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_1();
        if calls.cooldown == 0 {
            bar = bar.child(text("Ask allies").text_xs().text_color(rgb(TEXT_GOLD)));
            for kind in [
                RequestKind::Scout,
                RequestKind::Defend,
                RequestKind::Advance,
            ] {
                bar = bar.child(hud_button(
                    text(kind.label()),
                    mode == MapMode::Request(kind),
                    move || launch(ctrl, kind),
                ));
            }
        } else {
            bar = bar.child(
                text(format!("Next request in {}s", calls.cooldown))
                    .text_sm()
                    .text_color(rgb(TEXT_MUTED)),
            );
        }
        for call in &calls.active {
            bar = bar.child(reply(ctrl, call));
        }
        bar
    })
}

fn reply(ctrl: Controller, call: &MapCall) -> impl IntoElement + use<> {
    let place = summary(call);
    if call.ready > 0 {
        let label = if call.kind == RequestKind::Scout {
            "Send scout".into()
        } else {
            format!("Send {}", call.ready)
        };
        let id = call.id;
        return hud_button(text(format!("{place}   ·   {label}")), true, move || {
            ctrl.dispatch(Action::Tactical(TacticalAction::Answer(id)));
        })
        .into_element();
    }
    let status = if call.sender.is_none() {
        if call.total == 0 {
            "Requested".into()
        } else {
            format!("{} sent", call.total)
        }
    } else if call.sent != 0 {
        format!("Sent {}", call.sent)
    } else if call.kind == RequestKind::Scout {
        "No scout available".into()
    } else {
        "No idle troops".into()
    };
    text(format!("{place}   ·   {status}   {}s", call.remaining))
        .text_sm()
        .text_color(rgb(TEXT_MAIN))
        .into_element()
}

fn summary(call: &MapCall) -> String {
    let by = call.sender.as_deref().unwrap_or("You");
    let (x, y) = call.tile;
    format!("{by}   ·   {}  {x}, {y}", call.kind.label())
}

pub(super) fn notice(ctrl: Controller) -> impl IntoElement {
    let incoming = computed(move || {
        ctrl.hud.with(|h| {
            let active = &h.standings.calls.as_ref()?.active;
            active
                .iter()
                .find(|r| r.sender.is_some() && r.sent == 0)
                .map(summary)
                .or_else(|| {
                    let mine = active.iter().find(|r| r.sender.is_none() && r.total > 0)?;
                    Some(format!(
                        "Allies sent {}   ·   {}",
                        mine.total,
                        mine.kind.label()
                    ))
                })
        })
    });
    dynamic(move || {
        let Some(message) = incoming.get() else {
            return view();
        };
        view()
            .px_3()
            .py_2()
            .bg(rgba(0x0e3335f0))
            .border_l_1()
            .border_color(rgb(HUD_GOLD))
            .rounded_sm()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(HUD_CONTROL)))
            .on_press(move || ctrl.dispatch(Action::Camera(CameraAction::Map(MapMode::Territory))))
            .child(
                text(format!("⚑   {message}    G  ›"))
                    .text_color(rgb(TEXT_GOLD))
                    .text_sm(),
            )
    })
}

pub(super) fn instruction(kind: RequestKind) -> String {
    let plan = match kind {
        RequestKind::Scout => "Ask for a scout".into(),
        RequestKind::Defend => format!("Ask each ally for up to {} defenders", kind.limit()),
        RequestKind::Advance => format!(
            "Ask each ally to advance with up to {} troops",
            kind.limit()
        ),
    };
    format!("{plan}. Select a point on the map.")
}
