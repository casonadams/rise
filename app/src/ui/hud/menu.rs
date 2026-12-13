mod display;
use super::hud_button;
use crate::game::{Action, Control, Controller, Panel, Track};
use crate::ui::style::{
    BG_PANEL, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button, caption,
};
use nsh_core::prelude::*;

pub(super) fn controls(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(when(
            move || ctrl.room_code.get().is_none(),
            move || {
                view()
                    .flex_row()
                    .gap_1()
                    .child(hud_button(
                        text(move || if ctrl.paused.get() { "Resume" } else { "Pause" }),
                        false,
                        move || ctrl.dispatch(Action::Session(Control::Pause)),
                    ))
                    .child(hud_button(
                        text(move || format!("{}×", ctrl.speed.get().factor())),
                        false,
                        move || ctrl.dispatch(Action::Session(Control::Speed)),
                    ))
            },
        ))
        .child(hud_button(
            text(move || {
                ctrl.hud.with(|h| {
                    if h.winner.is_some() {
                        "Results"
                    } else {
                        "Goals"
                    }
                })
            }),
            false,
            move || open(ctrl, Panel::Standings),
        ))
        .child(hud_button(text("Menu"), false, move || {
            open(ctrl, Panel::Menu)
        }))
}

fn show_crest(panel: Panel) -> bool {
    match panel {
        Panel::Battlefield
        | Panel::Research
        | Panel::Wonders
        | Panel::Standings
        | Panel::Production => false,
        Panel::Menu | Panel::Guide => true,
        Panel::Saves | Panel::Display => false,
        Panel::Economy(_) | Panel::Cities(_) | Panel::Diplomacy | Panel::Council(_) => {
            window().height.0 > 625.
        }
    }
}

pub(super) fn layer(ctrl: Controller) -> impl IntoElement {
    when(
        move || ctrl.panel.get() != Panel::Battlefield,
        move || {
            view()
                .absolute()
                .inset_0()
                .bg(rgba(0x031416a8))
                .items_center()
                .justify_center()
                .p_3()
                .child(
                    view()
                        .max_w(move || {
                            px(match ctrl.panel.get() {
                                Panel::Wonders | Panel::Research => 1000.,
                                Panel::Production => 812.,
                                Panel::Standings | Panel::Saves | Panel::Display => 640.,
                                Panel::Economy(_) | Panel::Cities(_) => 792.,
                                Panel::Council(_) | Panel::Diplomacy => 882.,
                                Panel::Battlefield | Panel::Menu | Panel::Guide => 520.,
                            })
                        })
                        .w_full()
                        .overflow_hidden()
                        .bg(rgb(BG_PANEL))
                        .border_1()
                        .border_color(rgb(0xc4a674))
                        .rounded_sm()
                        .child(
                            scroll()
                                .max_h(|| px((window().height.0 - 32.).max(120.)))
                                .min_h(px(0.))
                                .flex_shrink(1.)
                                .child(
                                    view()
                                        .flex_shrink_0()
                                        .p_5()
                                        .gap_3()
                                        .child(when(
                                            move || show_crest(ctrl.panel.get()),
                                            || {
                                                native("rise.sun")
                                                    .key("menu-crest")
                                                    .w_full()
                                                    .h(px(42.))
                                            },
                                        ))
                                        .child(content(ctrl)),
                                ),
                        ),
                )
        },
    )
}

fn content(ctrl: Controller) -> impl IntoElement {
    dynamic(move || match ctrl.panel.get() {
        Panel::Menu => pause_menu(ctrl).into_element(),
        Panel::Saves => crate::ui::saves::choose(ctrl).into_element(),
        Panel::Economy(kind) => super::ledger::panel(ctrl, kind).into_element(),
        Panel::Cities(id) => super::cities::panel(ctrl, id).into_element(),
        Panel::Research => super::research::panel(ctrl).into_element(),
        Panel::Production => super::queues::panel(ctrl).into_element(),
        Panel::Wonders => super::wonders::panel(ctrl).into_element(),
        Panel::Diplomacy => super::diplomacy::panel(ctrl).into_element(),
        Panel::Council(seat) => super::council::panel(ctrl, seat).into_element(),
        Panel::Guide => guide(ctrl).into_element(),
        Panel::Display => display::panel(ctrl).into_element(),
        Panel::Standings => super::standings::report(ctrl).into_element(),
        Panel::Battlefield => view().into_element(),
    })
}

fn open(ctrl: Controller, panel: Panel) {
    ctrl.dispatch(Action::Session(Control::Panel(panel)));
}

fn heading(title: &'static str) -> impl IntoElement {
    text(title)
        .font_family(SERIF)
        .text_center()
        .text_size(px(30.))
        .text_color(rgb(TEXT_GOLD))
}

fn pause_menu(ctrl: Controller) -> impl IntoElement {
    let leaving = signal(false);
    dynamic(move || {
        if leaving.get() {
            confirm_exit(ctrl, leaving)
        } else {
            menu_options(ctrl, leaving)
        }
    })
}

fn menu_options(ctrl: Controller, leaving: Signal<bool>) -> View {
    let online = ctrl.room_code.get().is_some();
    let finished = ctrl.hud.with(|h| h.winner.is_some());
    let title = if finished {
        "Match complete"
    } else if online {
        "Online match"
    } else {
        "Game paused"
    };
    view()
        .gap_3()
        .child(heading(title))
        .child(session_hint(ctrl))
        .child(audio_options(ctrl))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button("Back to map", Emphasis::Primary, move || {
                    open(ctrl, Panel::Battlefield)
                }))
                .child(button("How to play", Emphasis::Secondary, move || {
                    open(ctrl, Panel::Guide)
                })),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button(
                    if finished {
                        "Match results"
                    } else {
                        "Victory goals and standings"
                    },
                    Emphasis::Secondary,
                    move || open(ctrl, Panel::Standings),
                ))
                .child(button(
                    "Display & controls",
                    Emphasis::Secondary,
                    move || open(ctrl, Panel::Display),
                )),
        )
        .child(when(
            move || !online && !finished,
            move || save_options(ctrl),
        ))
        .child(exit_options(ctrl, leaving))
        .child(
            text(move || ctrl.notice.get().unwrap_or_default())
                .text_center()
                .text_sm()
                .text_color(rgb(TEXT_GOLD)),
        )
}

fn exit_options(ctrl: Controller, leaving: Signal<bool>) -> View {
    let row = view().flex_row().gap_2();
    let voyage = ctrl.hud.with(|h| h.standings.expedition.is_some());
    if ctrl.hud.with(|h| h.winner.is_some()) {
        if voyage {
            return row.child(super::standings::return_button(ctrl));
        }
        return row.child(button("Main menu", Emphasis::Secondary, move || {
            ctrl.dispatch(Action::Leave)
        }));
    }
    let label = if voyage {
        "Withdraw and end season"
    } else if ctrl.room_code.get().is_some() {
        "Leave match"
    } else {
        "Exit without saving"
    };
    row.child(button(label, Emphasis::Secondary, move || {
        leaving.set(true)
    }))
}

fn confirm_exit(ctrl: Controller, leaving: Signal<bool>) -> View {
    let (title, message, approve, action) = if ctrl.hud.with(|h| h.standings.expedition.is_some()) {
        (
            "Withdraw from battle?",
            "Your expedition will end in defeat. The other crowns will take their turns.",
            "Accept defeat",
            Action::Crown(crate::game::CrownAction::Withdraw),
        )
    } else if ctrl.room_code.get().is_some() {
        let message = if ctrl.is_host.get() {
            "You are hosting. Leaving will end this session for everyone."
        } else {
            "You will lose control of your nation and return to the main menu."
        };
        ("Leave this match?", message, "Confirm leave", Action::Leave)
    } else {
        (
            "Exit without saving?",
            "You will lose any progress since the last save.",
            "Discard and exit",
            Action::Leave,
        )
    };
    view()
        .key("confirm-exit")
        .gap_3()
        .child(heading(title))
        .child(
            text(message)
                .text_sm()
                .text_center()
                .text_color(rgb(TEXT_MUTED)),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button("Cancel", Emphasis::Primary, move || {
                    leaving.set(false)
                }))
                .child(button(approve, Emphasis::Secondary, move || {
                    ctrl.dispatch(action.clone())
                })),
        )
}

fn audio_options(ctrl: Controller) -> impl IntoElement {
    let mut row = view().flex_row().gap_2();
    for track in [Track::Music, Track::Effects] {
        row = row.child(view().flex_1().flex_row().child(dynamic(move || {
            button(
                ctrl.audio.get().label(track),
                Emphasis::Secondary,
                move || ctrl.toggle_track(track),
            )
        })));
    }
    row
}

pub(super) fn session_hint(ctrl: Controller) -> impl IntoElement {
    let hint = if ctrl.hud.with(|h| h.standings.expedition.is_some()) {
        "Crown of Tides keeps a separate save. Reopen the campaign from the main menu to continue."
    } else if ctrl.room_code.get().is_some() {
        "Other players are still playing. The match continues while this menu is open."
    } else {
        "Autosaves every 30 seconds of game time. Manual saves are kept separately on this device."
    };
    text(hint)
        .text_sm()
        .text_center()
        .text_color(rgb(TEXT_MUTED))
}

fn save_options(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .child(button("Save game", Emphasis::Secondary, move || {
            if ctrl.hud.with(|h| h.standings.expedition.is_some()) {
                ctrl.dispatch(Action::Session(Control::Save(
                    crate::match_state::SaveSlot::Automatic,
                )))
            } else {
                open(ctrl, Panel::Saves)
            }
        }))
        .child(button("Save and exit", Emphasis::Secondary, move || {
            ctrl.dispatch(Action::Session(Control::SaveAndQuit))
        }))
}

const FIELD_GUIDE: &[(&str, &str)] = &[
    (
        "THE OPENING",
        "Your farms and timber camp are staffed. Press C for your capital and train a citizen. Right-click a resource deposit to gather it. Press . to find any idle citizen.",
    ),
    (
        "READ YOUR CITY",
        "Use Labels or press Tab to show building names, work slots and production times. Select a label to manage that building. A gold plus assigns the nearest idle citizen to an open job.",
    ),
    (
        "BUILDING CREWS",
        "Timed projects use the nearest idle citizen if no builder is selected. Select up to three citizens or right-click a site to help. Two workers build 50% faster and three build twice as fast. They return to open jobs after building. Move everyone away to cancel for a refund.",
    ),
    (
        "COMPARE SITES",
        "Use Next site to preview a plot without spending. For a City or Fort, gold marks known neutral land within reach. Scout new ground to improve the estimate. Click a site or lift your finger there to build.",
    ),
    (
        "PLACE MORE THAN ONE",
        "Hold Shift and click to place several buildings of the same kind. Select a group of citizens before placing Farms to assign a different worker to each. Make the final click without Shift to finish.",
    ),
    (
        "GROW YOUR CITIES",
        "Press L to select a Library, or Shift+L to plan research and see what each level unlocks. Complete two technologies to reach Classical. Civic supports another city. Science unlocks the Granary to improve local farms.",
    ),
    (
        "TEAM SIGNALS",
        "In a team match press G, choose Scout, Defend or Advance, then mark a point. Respond to a teammate from the same map. Your nearest idle troops or an available scout will head there. Hold orders stay in place.",
    ),
    (
        "DIPLOMACY",
        "In a free-for-all, press T on the battlefield to send a treaty offer once both nations reach Classical. Each nation can negotiate one agreement at a time. Fighting stops while the treaty lasts. Vision, territories and victory remain separate.",
    ),
    (
        "CITY PLANNING",
        "Select a city and press O to see the buildings that count toward its growth. Create a variety of facilities close to the center to support more people and extend your borders. Visit an existing facility from the plan to manage its orders.",
    ),
    (
        "INCOME AND TRADE",
        "Press B or select a resource for a city breakdown, worker controls and lost income. Research Commerce to lift limits. Build a Market for caravans and send merchants to rare goods.",
    ),
    (
        "PRODUCTION",
        "Open Queues with Shift+P. Check remaining work, jump to a builder or see every training site. Add recruits, cancel the last order for a refund or repeat training as space and resources allow.",
    ),
    (
        "TRADE ROUTES",
        "New caravans and trade ships find their own routes. Press Shift+T to connect a different pair of cities or harbors. Compare earnings before you commit. A route pays a bonus for the first delivery each way and regular Wealth after a round trip.",
    ),
    (
        "NATIONAL COUNCIL",
        "Press Y to choose your charter. Protect your capital during the vote. Later you can combine a charter and a reform. Withdraw a pending vote for a full refund.",
    ),
    (
        "MAP AND SAILING",
        "Press G for a map of known territory. R shows resources and T shows borders. Select a location to return there. Build a Harbor on accessible coast for fishing, shipping and a fleet.",
    ),
    (
        "AIRFIELDS",
        "Use Oil to send a survey over the fog, drop healing supplies on visible land or airlift reserves to a friendly city or fort. Choose a flight, then point to the map or minimap. Later ages extend range.",
    ),
    (
        "DEFEND AND EXPAND",
        "Build a Barracks with a citizen. Select a producer and right-click the map to set a rally point. Drag over troops to select the army. Shift+A targets an attack move. Use supply wagons in hostile territory.",
    ),
    (
        "KEEP VETERANS ALIVE",
        "Soldiers and warships gain experience by fighting other combat units. Each gold chevron raises damage. Press Shift+R to send only the wounded back to a city, fort or harbor. Healing begins after a few seconds out of combat.",
    ),
    (
        "TOWN BELL",
        "Select a city and press I to call nearby citizens to safety. Press I again to return them to work, even on the way. Builders keep working. Use Garrison on selected citizens to shelter just that group.",
    ),
    (
        "MARCH IN FORMATION",
        "Select a group and press U to cycle through Block, Line, Column and Wedge. Right-drag from your destination toward the direction to face. Use Waypoints or Shift+right-click to add stops.",
    ),
    (
        "LOST LANDMARKS",
        "Press Q with a scout or nothing selected. Scouts stop at ruins marked with gold rings. The first nation to finish a survey gets a cache. Expand your borders over surveyed sites for a steady income. Tab shows jobs and timers at home.",
    ),
    (
        "FIELD ORDERS",
        "H holds position. P sets a patrol, E assigns an escort, Z stops current orders. Right-click a damaged building with a citizen to repair it, or press R and choose the site.",
    ),
    (
        "READING ORDERS",
        "Follow the route from your selection to a gold job marker, teal support marker or red target. Hover over a rival to see how many units can engage. Inspect with one unit to check damage per hit.",
    ),
    (
        "CAPTURING A CITY",
        "Right-click a breached city to enter the ring. Bring infantry and outnumber each rival side. Two minutes of occupation transfers the city. Holding a capital for three minutes defeats its former ruler.",
    ),
    (
        "VICTORY",
        "Open Goals to check each nation’s progress. Standard rules allow victory by conquest, wonders, science or territorial control. Dominion allows conquest and territory. Prestige rewards the highest score at 15 minutes if several sides remain.",
    ),
    (
        "CONTROLS",
        "Move with WASD, arrows, Shift+drag or the minimap. Zoom with the wheel. Shift-click to add or remove units. Double-click a unit for its type on screen. Ctrl+number sets a group. Press its number to recall and again to center. Space pauses solo play. Esc cancels or opens the menu.",
    ),
    (
        "TOUCH",
        "Tap to select, hold to give orders. Drag to pan and pinch to zoom. Use Inspect to read a site without changing your selection, or Select area to draw a box. Drag a building preview to the site and lift to confirm.",
    ),
];

fn guide(ctrl: Controller) -> impl IntoElement {
    let mut content = view()
        .gap_3()
        .child(heading("How to play"))
        .child(view().flex_row().child(dynamic(move || {
            let mode = ctrl.guidance.get();
            button(mode.label(), Emphasis::Secondary, move || {
                ctrl.set_guidance(mode.toggle())
            })
        })));
    for &(title, detail) in FIELD_GUIDE {
        content = content.child(
            view()
                .gap_1()
                .pt_2()
                .border_t_1()
                .border_color(rgb(EDGE))
                .child(caption(title))
                .child(text(detail).text_sm().text_color(rgb(TEXT_MAIN))),
        );
    }
    content.child(
        view()
            .flex_row()
            .gap_2()
            .child(button("Menu", Emphasis::Secondary, move || {
                open(ctrl, Panel::Menu)
            }))
            .child(button("Back to map", Emphasis::Primary, move || {
                open(ctrl, Panel::Battlefield)
            })),
    )
}
