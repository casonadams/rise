mod crown;
mod home;
mod hud;
mod lobby;
mod nations;
mod saves;
mod style;

#[cfg(test)]
mod tests;

use nsh_core::prelude::*;

use crate::game::{Controller, Screen};
use style::{BG_PAGE, TEXT_MAIN};

fn clock(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(crate) fn root(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_1()
        .bg(rgb(BG_PAGE))
        .text_color(rgb(TEXT_MAIN))
        .child(dynamic(move || match ctrl.screen.get() {
            Screen::Home => home::screen(ctrl).into_element(),
            Screen::Crown => crown::screen(ctrl).into_element(),
            Screen::Lobby => lobby::screen(ctrl).into_element(),
            Screen::Playing => hud::screen(ctrl).into_element(),
            Screen::Replay => hud::replay::screen(ctrl).into_element(),
        }))
}
