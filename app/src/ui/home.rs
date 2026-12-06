use nsh_base::input;
use nsh_core::prelude::*;
use rise_core::Nation;
use rise_net::RoomCode;

use crate::game::{Action, Controller};
use crate::identity::{save_name, saved_name};
use crate::ui::style::{BG_PANEL, BG_SECONDARY, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button};

pub(crate) fn screen(ctrl: Controller) -> impl IntoElement {
    let name = signal(saved_name());
    let nation = signal(Nation::Rome);
    let code_input = signal(String::new());
    let error = signal(Option::<String>::None);

    view().flex_1().items_center().justify_center().p_6().child(
        view()
            .w(px(420.0))
            .p_6()
            .rounded_xl()
            .bg(rgb(BG_PANEL))
            .gap_4()
            .child(
                text("RISE")
                    .text_3xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(TEXT_GOLD)),
            )
            .child(
                text("Lead a nation from its first town. Scout the map, raise an army and take the rival cities.")
                    .text_sm()
                    .text_color(rgb(TEXT_MUTED)),
            )
            .child(empire_name_field(name))
            .child(nation_picker(nation))
            .child(play_buttons(ctrl, name, nation))
            .child(join_room_row(ctrl, name, code_input, error))
            .child(
                text(move || {
                    error
                        .get()
                        .or_else(|| ctrl.notice.get())
                        .unwrap_or_default()
                })
                .text_xs()
                .text_color(rgb(TEXT_MAIN)),
            ),
    )
}

fn empire_name_field(name: Signal<String>) -> impl IntoElement {
    view()
        .gap_1()
        .child(text("Empire Name").text_xs().text_color(rgb(TEXT_MUTED)))
        .child(
            input()
                .value(move || name.get())
                .placeholder("Commander")
                .on_change(move |v: &str| {
                    save_name(v);
                    name.set(v.to_owned());
                }),
        )
}

fn nation_picker(nation: Signal<Nation>) -> impl IntoElement {
    view()
        .gap_1()
        .child(text("Nation").text_xs().text_color(rgb(TEXT_MUTED)))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(rgb(BG_SECONDARY))
                .active(|s| s.opacity(0.8))
                .on_press(move || nation.set(nation.get().next()))
                .child(
                    view()
                        .gap_1()
                        .child(
                            text(move || {
                                let spec = nation.get().spec();
                                format!("{} - {}", spec.name, spec.power_name)
                            })
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT_GOLD)),
                        )
                        .child(
                            text(move || nation.get().spec().summary)
                                .text_xs()
                                .text_color(rgb(TEXT_MUTED)),
                        ),
                )
                .child(text("Next >").text_xs().text_color(rgb(TEXT_MAIN))),
        )
}

fn play_buttons(
    ctrl: Controller,
    name: Signal<String>,
    nation: Signal<Nation>,
) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .child(button("Play Solo Skirmish", true, move || {
            let player = non_empty_name(&name.get());
            ctrl.dispatch(Action::StartSolo {
                name: player,
                nation: nation.get(),
            });
        }))
        .child(button("Host Online", false, move || {
            let player = non_empty_name(&name.get());
            ctrl.dispatch(Action::HostOnline { name: player });
        }))
}

fn join_room_row(
    ctrl: Controller,
    name: Signal<String>,
    code_input: Signal<String>,
    error: Signal<Option<String>>,
) -> impl IntoElement {
    view()
        .gap_2()
        .child(text("Join Room Code").text_xs().text_color(rgb(TEXT_MUTED)))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    view().flex_1().child(
                        input()
                            .value(move || code_input.get())
                            .placeholder("ABC234")
                            .on_change(move |v: &str| code_input.set(v.to_owned())),
                    ),
                )
                .child(button("Join", false, move || {
                    match RoomCode::parse(&code_input.get()) {
                        Ok(code) => {
                            error.set(None);
                            ctrl.dispatch(Action::JoinOnline {
                                name: non_empty_name(&name.get()),
                                code,
                            });
                        }
                        Err(e) => error.set(Some(e.to_string())),
                    }
                })),
        )
}

fn non_empty_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "Commander".to_owned()
    } else {
        trimmed.to_owned()
    }
}
