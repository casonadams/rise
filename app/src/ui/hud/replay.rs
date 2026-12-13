mod timeline;

use super::{camera_event, cursor, hover, hud_button, parse_rect, shortcuts, viewport};
use crate::{
    game::{Action, CameraAction, Controller, Progress, ReplayAction},
    match_state::{
        ClickKind,
        recording::{Highlight, Moment},
    },
    ui::style::{
        BG_PAGE, BG_PANEL, EDGE, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, accent, caption, sprite,
    },
};
use nsh_core::prelude::*;
use rise_core::{FactionId, TICKS_PER_SECOND, Tick};
use rise_render::{MapMode, art::Sprite};

pub(in crate::ui) fn screen(ctrl: Controller) -> impl IntoElement {
    let events = signal(false);
    view()
        .flex_1()
        .bg(rgb(BG_PAGE))
        .child(header(ctrl))
        .child(
            view()
                .flex_1()
                .child(
                    viewport(ctrl)
                        .on_native_event(move |event: &NativeEvent| input(ctrl, events, event)),
                )
                .child(when(move || events.get(), move || highlights(ctrl, events))),
        )
        .child(timeline::bar(ctrl))
        .child(controls(ctrl, events))
}

fn dispatch(ctrl: Controller, action: ReplayAction) {
    ctrl.dispatch(Action::Replay(action));
}

fn toggle_map(ctrl: Controller) {
    let open = ctrl.hud.with(|h| h.map.expanded());
    let mode = if open {
        MapMode::Inset
    } else {
        MapMode::Territory
    };
    ctrl.dispatch(Action::Camera(CameraAction::Map(mode)));
}

fn input(ctrl: Controller, events: Signal<bool>, e: &NativeEvent) {
    match e.name.as_ref() {
        "cancel" if events.get() => events.set(false),
        "cancel" if ctrl.hud.with(|h| h.map.expanded()) => toggle_map(ctrl),
        "cancel" => dispatch(ctrl, ReplayAction::Close),
        "pause" => dispatch(ctrl, ReplayAction::Toggle),
        "labels" => super::strategy::labels(ctrl),
        "speed" => dispatch(ctrl, ReplayAction::Speed),
        "order_key" if e.data["key"].as_str() == Some("g") => toggle_map(ctrl),
        "order_key" => {
            if let Some(target) = e.data["key"].as_str().and_then(shortcuts::target) {
                ctrl.dispatch(Action::QuickSelect(target));
            }
        }
        "click" => {
            let (x, y) = cursor(e);
            ctrl.dispatch(Action::Click {
                x,
                y,
                kind: ClickKind::Select,
            });
        }
        "box_select" => ctrl.dispatch(Action::BoxSelect(parse_rect(e))),
        "hover" => hover(ctrl, e),
        "pan" | "drag" | "zoom" | "pinch" | "box_preview" | "clear_drag" => camera_event(ctrl, e),
        _ => {}
    }
}

fn header(ctrl: Controller) -> impl IntoElement {
    view()
        .bg(rgb(BG_PANEL))
        .gap_1()
        .px_3()
        .py_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(caption("REPLAY"))
                .child(
                    text(move || {
                        ctrl.progress
                            .with(|progress| {
                                let p = progress.as_ref()?;
                                let seat = p.seats.iter().find(|s| s.id == p.viewer)?;
                                Some(format!(
                                    "{}  ·  {}",
                                    seat.player,
                                    ctrl.hud.with(|h| h.age.label())
                                ))
                            })
                            .unwrap_or_default()
                    })
                    .text_sm()
                    .text_color(rgb(TEXT_GOLD)),
                )
                .child(when(|| window().width.0 >= 910., move || stockpile(ctrl)))
                .child(hud_button(text("Exit"), false, move || {
                    dispatch(ctrl, ReplayAction::Close)
                })),
        )
        .child(viewpoints(ctrl))
}

fn stockpile(ctrl: Controller) -> View {
    let mut row = view().flex_row().gap_3().items_center();
    for kind in rise_core::ResourceKind::ALL {
        row = row.child(
            view()
                .flex_row()
                .gap_1()
                .items_center()
                .child(sprite(Sprite::resource(kind), 22.))
                .child(
                    text(move || ctrl.hud.with(|h| h.resources.amount(kind).to_string()))
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                ),
        );
    }
    row
}

fn viewpoints(ctrl: Controller) -> View {
    let mut row = view()
        .flex_row()
        .gap_1()
        .items_center()
        .justify_center()
        .flex_wrap();
    let Some(p) = ctrl.progress.get_untracked() else {
        return row;
    };
    for seat in p.seats.iter() {
        let id = seat.id;
        let active = computed(move || {
            ctrl.progress
                .with(|p| p.as_ref().is_some_and(|p| p.viewer == id))
        });
        let name = nation(&p, id);
        row = row.child(dynamic(move || {
            view()
                .flex_row()
                .gap_1()
                .items_center()
                .child(view().w(px(5.)).h(px(23.)).bg(rgb(accent(id))))
                .child(hud_button(text(name.clone()), active.get(), move || {
                    dispatch(ctrl, ReplayAction::Watch(id))
                }))
        }));
    }
    row
}

fn controls(ctrl: Controller, events: Signal<bool>) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_wrap()
        .px_3()
        .pb_2()
        .gap_2()
        .child(hud_button(text("−15s"), false, move || skip(ctrl, -15)))
        .child(hud_button(
            text(move || toggle_label(ctrl)),
            true,
            move || dispatch(ctrl, ReplayAction::Toggle),
        ))
        .child(hud_button(text("+15s"), false, move || skip(ctrl, 15)))
        .child(hud_button(
            text(move || format!("{}×", ctrl.speed.get().factor())),
            false,
            move || dispatch(ctrl, ReplayAction::Speed),
        ))
        .child(hud_button(text("Map"), false, move || toggle_map(ctrl)))
        .child(super::strategy::label_button(ctrl))
        .child(dynamic(move || {
            hud_button(text("Highlights"), events.get(), move || {
                events.update(|v| *v = !*v)
            })
        }))
        .child(when(
            || window().width.0 >= 920.,
            move || {
                view().w(px(352.)).child(
                    text(move || status(ctrl))
                        .text_sm()
                        .text_color(rgb(TEXT_MUTED)),
                )
            },
        ))
}

fn toggle_label(ctrl: Controller) -> &'static str {
    if ctrl
        .progress
        .with(|p| p.as_ref().is_some_and(|p| p.position == p.end))
    {
        "Restart"
    } else if ctrl.paused.get() {
        "Play"
    } else {
        "Pause"
    }
}

fn skip(ctrl: Controller, seconds: i64) {
    if let Some(p) = ctrl.progress.get_untracked() {
        let offset = seconds * i64::from(TICKS_PER_SECOND);
        let current = p.seeking.unwrap_or(p.position).0;
        dispatch(
            ctrl,
            ReplayAction::Jump(Tick(current.saturating_add_signed(offset))),
        );
    }
}

fn status(ctrl: Controller) -> String {
    ctrl.hud.with(|h| {
        if let Some(winner) = &h.winner {
            return format!("{winner} won");
        }
        if h.selected_count > 0 {
            return h.selected_label.clone();
        }
        format!(
            "{}   ·   Population {}/{}   ·   {}",
            super::counted(h.cities.0, "city", "cities"),
            h.pop_used,
            h.pop_cap,
            super::counted(
                usize::from(h.wonder_points),
                "wonder point",
                "wonder points"
            )
        )
    })
}

fn timestamp(t: Tick) -> String {
    crate::ui::clock(t.0 / u64::from(TICKS_PER_SECOND))
}

fn highlights(ctrl: Controller, events: Signal<bool>) -> View {
    let mut list = view().gap_1();
    if let Some(progress) = ctrl.progress.get_untracked() {
        for &moment in progress.moments.iter() {
            list = list.child(entry(ctrl, events, &progress, moment));
        }
        if progress.moments.is_empty() {
            list = list.child(
                text("No major events recorded.")
                    .text_sm()
                    .text_color(rgb(TEXT_MUTED)),
            );
        }
    }
    view()
        .absolute()
        .right(px(8.))
        .top(px(6.))
        .bottom(px(6.))
        .w(|| px((window().width.0 - 18.).min(328.)))
        .bg(rgba(0x092328f7))
        .border_1()
        .border_color(rgb(EDGE))
        .p_3()
        .rounded_sm()
        .gap_2()
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .child(caption("HIGHLIGHTS"))
                .child(hud_button(text("Close"), false, move || events.set(false))),
        )
        .child(scroll().flex_1().child(list))
}

fn nation(progress: &Progress, owner: FactionId) -> String {
    let Some(seat) = progress.seats.iter().find(|s| s.id == owner) else {
        return "Player".into();
    };
    let name = seat.nation.spec().name;
    if progress
        .seats
        .iter()
        .any(|other| other.id != owner && other.nation == seat.nation)
    {
        format!("{name} P{}", owner.seat_number())
    } else {
        name.into()
    }
}

fn entry(ctrl: Controller, events: Signal<bool>, progress: &Progress, moment: Moment) -> View {
    let title = match moment.kind {
        Highlight::City => "New city",
        Highlight::Battle => "Battle",
        Highlight::Breach => "City breached",
        Highlight::Advance(age) => age.label(),
        Highlight::Wonder(kind) => kind.spec().label,
    };
    let who = nation(progress, moment.owner);
    view()
        .flex_row()
        .gap_2()
        .items_center()
        .py_2()
        .px_2()
        .border_l_1()
        .border_color(rgb(accent(moment.owner)))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x225157)))
        .child(
            text(timestamp(moment.tick))
                .text_sm()
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            text(format!("{who}  ·  {title}"))
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        )
        .on_press(move || {
            events.set(false);
            dispatch(ctrl, ReplayAction::Highlight(moment));
        })
}
