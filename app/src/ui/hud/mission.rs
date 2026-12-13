use super::{Deck, adviser, quick_select};
use crate::game::{Action, CameraAction, Controller};
use crate::match_state::{HudState, QuickSelect};
use crate::ui::style::{TEXT_GOLD, TEXT_MAIN};
use nsh_core::prelude::*;
use rise_core::sim::Chapter;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shortcut {
    Locate(&'static str),
    Select(QuickSelect, &'static str),
}

fn shortcut(h: &HudState) -> Option<Shortcut> {
    if h.winner.is_some()
        || h.standings.defeated
        || h.standings.objectives.iter().all(|p| p.complete())
    {
        return None;
    }
    match h.standings.chapter? {
        Chapter::Lifeline => return Some(Shortcut::Locate("Lantern Bay")),
        Chapter::Bridgehead => return Some(Shortcut::Locate("Northern crossing")),
        Chapter::Landfall
        | Chapter::LongWatch
        | Chapter::Crossroads
        | Chapter::Foundries
        | Chapter::Reckoning
        | Chapter::Assembly => {}
    }
    let target = adviser::mission_advice(h)?.0;
    let name = match target {
        QuickSelect::Building(kind) => kind.spec().label,
        QuickSelect::Unit(kind) => kind.spec_in(h.age).label,
        QuickSelect::IdleCitizen => "Idle citizen",
        QuickSelect::Military => "Next soldier",
        QuickSelect::Army => "Army",
        QuickSelect::Fleet => "Fleet",
        QuickSelect::Entity(_) => "Objective",
    };
    Some(Shortcut::Select(target, name))
}

pub(super) fn tracker(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let goal = computed(move || ctrl.hud.with(shortcut));
    let alert = computed(move || ctrl.hud.with(|h| h.standings.alert.is_some()));
    dynamic(move || {
        let Some(action) = goal.get() else {
            return view().absolute().into_element();
        };
        if window().width.0 < 680. && alert.get() {
            return view().absolute().into_element();
        }
        let (title, name) = match action {
            Shortcut::Locate(name) => ("◆  Locate", name),
            Shortcut::Select(_, name) => ("◆  Select", name),
        };
        view()
            .absolute()
            .top(move || px(if alert.get() { 54. } else { 10. }))
            .right(px(12.))
            .max_w(|| px((window().width.0 - 24.).min(410.)))
            .flex_row()
            .items_center()
            .border_1()
            .border_color(rgb(0x958661))
            .bg(rgba(0x082128ed))
            .rounded_sm()
            .gap_2()
            .py_2()
            .px_3()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x17464a)))
            .on_press(move || match action {
                Shortcut::Locate(_) => ctrl.dispatch(Action::Camera(CameraAction::FocusObjective)),
                Shortcut::Select(target, _) => quick_select(ctrl, deck, target),
            })
            .child(
                text(title)
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(TEXT_GOLD)),
            )
            .child(text(name).text_sm().text_color(rgb(TEXT_MAIN)))
            .into_element()
    })
}
