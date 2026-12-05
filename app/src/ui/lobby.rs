use nsh_core::prelude::*;
use rise_net::SeatKind;

use crate::game::{Action, Controller};
use crate::ui::style::{BG_PANEL, BG_SECONDARY, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button};

pub(super) fn screen(ctrl: Controller) -> impl IntoElement {
    view().flex_1().items_center().justify_center().p_6().child(
        view()
            .w(px(460.0))
            .p_6()
            .rounded_xl()
            .bg(rgb(BG_PANEL))
            .gap_4()
            .child(
                text(move || {
                    let code = ctrl
                        .room_code
                        .get()
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "------".into());
                    format!("Room {code}")
                })
                .text_2xl()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT_GOLD)),
            )
            .child(
                text("Share this 6-character code so friends can join over iroh.")
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED)),
            )
            .child(seat_list(ctrl))
            .child(lobby_actions(ctrl))
            .child(
                text(move || ctrl.notice.get().unwrap_or_default())
                    .text_xs()
                    .text_color(rgb(TEXT_MAIN)),
            ),
    )
}

fn seat_list(ctrl: Controller) -> impl IntoElement {
    view().gap_2().child(dynamic(move || {
        let seats = ctrl.seats.get();
        let mut list = view().gap_2();
        for seat in seats {
            let status = match seat.kind {
                SeatKind::Human {
                    connected: true, ..
                } => "Human (ready)",
                SeatKind::Human {
                    connected: false, ..
                } => "Human (offline)",
                SeatKind::Ai => "AI Empire",
            };
            list = list.child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .bg(rgb(BG_SECONDARY))
                    .child(
                        text(format!("P{}: {}", seat.faction.0 + 1, seat.name))
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT_MAIN)),
                    )
                    .child(text(status).text_xs().text_color(rgb(TEXT_MUTED))),
            );
        }
        list.into_element()
    }))
}

fn lobby_actions(ctrl: Controller) -> impl IntoElement {
    view().flex_row().gap_2().child(dynamic(move || {
        let mut row = view().flex_row().gap_2();
        if ctrl.is_host.get() {
            row = row
                .child(button("Start Match", true, move || {
                    ctrl.dispatch(Action::StartLobbyMatch);
                }))
                .child(button("+ Add AI", false, move || {
                    ctrl.dispatch(Action::AddAi);
                }));
        }
        row = row.child(button("Leave", false, move || {
            ctrl.dispatch(Action::Leave);
        }));
        row.into_element()
    }))
}
