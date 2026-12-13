use super::{Action, Controller, TEXT_GOLD, TEXT_MUTED, hud_button, switch};
use crate::game::TacticalAction;
use crate::match_state::routes::Shipping;
use nsh_core::prelude::*;
use rise_core::EntityId;
use rise_render::{MapMode, overview::RouteMap};

fn carrier(ctrl: Controller, id: EntityId) {
    switch(ctrl, MapMode::Trade(RouteMap::Carrier(id)));
}

pub(super) fn planner(ctrl: Controller) -> impl IntoElement {
    let state = computed(move || ctrl.hud.with(|h| (h.shipping.clone(), h.map)));
    dynamic(move || {
        let (Some(schedule), MapMode::Trade(draft)) = state.get() else {
            return view().child(text("Connect two cities with a caravan from a Market or two harbors with a trade ship.")
                .text_center().text_sm().text_color(rgb(TEXT_GOLD)));
        };
        view()
            .gap_1()
            .child(carousel(ctrl, &schedule))
            .child(review(ctrl, schedule, draft))
    })
}

fn centered() -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_wrap()
        .gap_2()
}

fn summary(message: String, color: u32) -> Text {
    text(message)
        .max_w(|| px((window().width.0 - 24.).max(1.)))
        .text_size(px(13.))
        .text_center()
        .text_color(rgb(color))
}

fn carousel(ctrl: Controller, routes: &Shipping) -> View {
    let mut row = centered();
    let title = text(routes.label.clone())
        .text_sm()
        .text_color(rgb(TEXT_GOLD));
    row = if let Some((prev, next)) = routes.neighbors {
        row.child(hud_button(text("‹"), false, move || carrier(ctrl, prev)))
            .child(title)
            .child(hud_button(text("›"), false, move || carrier(ctrl, next)))
    } else {
        row.child(title)
    };
    row.child(summary(routes.status.clone(), TEXT_MUTED))
}

fn review(ctrl: Controller, schedule: Shipping, draft: RouteMap) -> View {
    let mut row = centered()
        .min_h(px(30.))
        .child(summary(schedule.instruction, TEXT_GOLD));
    let mut actions = centered();
    if let Some(plan) = schedule.confirm {
        actions = actions.child(hud_button(text("Set route"), true, move || {
            ctrl.dispatch(Action::Tactical(TacticalAction::Trade(
                crate::game::TradeAction::Route(plan),
            )))
        }));
    }
    if let Some(id) = draft.carrier()
        && draft.origin().is_some()
    {
        actions = actions.child(hud_button(text("Reset"), false, move || carrier(ctrl, id)));
        row = row.child(actions);
    }
    row
}
