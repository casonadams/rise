use nsh_core::prelude::*;
use rise_core::{FactionId, sim::Teams};
use rise_net::{Lobby, LobbyChange, RoomRules, SeatInfo, SeatKind};

use crate::game::{Action, Controller};
use crate::ui::style::{
    BG_PANEL, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button,
    caption, harbor, pressable,
};

pub(super) fn screen(ctrl: Controller) -> impl IntoElement {
    let rules = computed(move || ctrl.lobby.with(|l| l.rules));
    let panel = view()
        .w(|| px((window().width.0 - 24.).clamp(264., 640.)))
        .p_4()
        .rounded_sm()
        .border_1()
        .border_color(rgb(TEXT_GOLD))
        .bg(rgba(0x0e282df5))
        .gap_3()
        .child(caption("MULTIPLAYER"))
        .child(
            text(move || {
                let code = ctrl
                    .room_code
                    .get()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "------".into());
                format!("Room {code}")
            })
            .font_family(SERIF)
            .text_2xl()
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            text("Share this code with friends. They can enter it under Join Online.")
                .text_sm()
                .text_color(rgb(TEXT_MUTED)),
        )
        .child(dynamic(move || rule_pickers(ctrl, rules.get())))
        .child(dynamic(move || {
            ctrl.lobby.with(|lobby| seat_list(ctrl, lobby))
        }))
        .child(lobby_actions(ctrl))
        .child(
            text(move || ctrl.notice.get().unwrap_or_default())
                .text_xs()
                .text_color(rgb(TEXT_MAIN)),
        );
    harbor().child(
        scroll().flex_1().child(
            view()
                .min_h(|| px(window().height.0))
                .py_4()
                .justify_center()
                .items_center()
                .child(panel),
        ),
    )
}

fn control(ctrl: Controller, label: &str, change: LobbyChange) -> impl IntoElement {
    let body = view()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(rgb(BG_PANEL))
        .border_1()
        .border_color(rgb(EDGE));
    pressable(body, text(label.to_owned()), TEXT_GOLD, move || {
        ctrl.dispatch(Action::Configure(change))
    })
}

fn rule_pickers(ctrl: Controller, rules: RoomRules) -> View {
    let s = rules.settings;
    type RulePicker = (&'static str, &'static str, fn(&mut RoomRules));
    let options: [RulePicker; 5] = [
        ("Map", s.landscape.label(), |r| {
            r.settings.landscape = r.settings.landscape.next()
        }),
        ("Start", s.opening.age().label(), |r| {
            r.settings.opening = r.settings.opening.next()
        }),
        ("AI", rules.difficulty.label(), |r| {
            r.difficulty = r.difficulty.next()
        }),
        ("Sides", s.teams.label(), |r| {
            r.settings.teams = r.settings.teams.next()
        }),
        ("Victory", s.victory.label(), |r| {
            r.settings.victory = r.settings.victory.next()
        }),
    ];
    let mut row = view().flex_row().flex_wrap().gap_1();
    for (name, choice, advance) in options {
        let mut next = rules;
        advance(&mut next);
        let mut field = view()
            .gap_1()
            .px_1()
            .child(text(name).text_xs().text_color(rgb(TEXT_MUTED)));
        if ctrl.is_host.get() {
            field = field.child(control(
                ctrl,
                &format!("{choice}  ›"),
                LobbyChange::Rules(next),
            ));
        } else {
            field = field.child(text(choice.to_owned()).text_sm().text_color(rgb(TEXT_MAIN)));
        }
        row = row.child(field);
    }
    view().gap_2().child(row).child(
        text(crate::skirmish::victory_hint(s.victory))
            .text_xs()
            .text_color(rgb(TEXT_MUTED)),
    )
}

fn seat_list(ctrl: Controller, lobby: &Lobby) -> View {
    let mut list = view().gap_1();
    for seat in &lobby.seats {
        list = list.child(seat_row(ctrl, lobby, seat));
    }
    let needed = lobby.players_at_start().saturating_sub(lobby.seats.len());
    let label = match needed {
        0 => format!(
            "{} of {} seats taken",
            lobby.seats.len(),
            rise_net::MAX_PLAYERS
        ),
        1 => "One open seat will be filled by an AI at the start.".into(),
        count => format!("{count} open seats will be filled by AI at the start."),
    };
    list.child(text(label).text_xs().text_color(rgb(TEXT_MUTED)))
}

fn seat_status(kind: &SeatKind) -> &'static str {
    match kind {
        SeatKind::Human {
            connected: true, ..
        } => "Human (ready)",
        SeatKind::Human {
            connected: false, ..
        } => "Human (offline)",
        SeatKind::Ai => "AI Empire",
    }
}

fn seat_row(ctrl: Controller, lobby: &Lobby, seat: &SeatInfo) -> View {
    let id = seat.faction;
    let accent = super::style::accent(id);
    let status = seat_status(&seat.kind);
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .px_2()
        .py_2()
        .gap_2()
        .rounded_sm()
        .bg(rgb(BG_SECONDARY))
        .border_l_1()
        .border_color(rgb(accent))
        .child(view().w(px(10.)).h(px(10.)).bg(rgb(accent)))
        .child(
            view()
                .flex_1()
                .min_w(px(105.))
                .child(
                    text(format!("P{}: {}", id.seat_number(), seat.name))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT_MAIN)),
                )
                .child(text(status).text_xs().text_color(rgb(TEXT_MUTED))),
        );
    let teams = lobby.rules.settings.teams;
    if teams == Teams::TwoSides {
        let side = if teams.allied(id, FactionId(0)) {
            "Team 1"
        } else {
            "Team 2"
        };
        row = row.child(text(side).text_xs().text_color(rgb(TEXT_GOLD)));
    }
    let nation = seat.nation.spec().name;
    if ctrl.is_host.get() && (id == FactionId(0) || seat.kind == SeatKind::Ai) {
        row = row.child(control(
            ctrl,
            &format!("{nation}  ›"),
            LobbyChange::CycleNation(id),
        ));
    } else {
        row = row.child(text(nation).text_sm().text_color(rgb(TEXT_MAIN)));
    }
    if ctrl.is_host.get() && seat.kind == SeatKind::Ai {
        row = row.child(control(ctrl, "Remove", LobbyChange::RemoveAi(id)));
    } else if ctrl.is_host.get() && lobby.can_switch(id) {
        row = row.child(control(ctrl, "Switch team", LobbyChange::SwitchSide(id)));
    }
    row
}

fn lobby_actions(ctrl: Controller) -> impl IntoElement {
    dynamic(move || {
        let mut row = view().flex_row().gap_2();
        if ctrl.is_host.get() {
            row = row
                .child(button("Start Match", Emphasis::Primary, move || {
                    ctrl.dispatch(Action::StartLobbyMatch)
                }))
                .child(button("+ Add AI", Emphasis::Secondary, move || {
                    ctrl.dispatch(Action::AddAi)
                }));
        }
        row.child(button("Leave", Emphasis::Secondary, move || {
            ctrl.dispatch(Action::Leave)
        }))
    })
}
