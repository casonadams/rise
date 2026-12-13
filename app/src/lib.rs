mod campaign;
#[cfg(target_arch = "wasm32")]
mod entropy;
mod game;
mod identity;
mod match_state;
mod net_session;
mod skirmish;
mod ui;

use nsh_core::prelude::*;

#[native_module("rise/app")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    ui::root(game::Controller::start())
}

#[cfg(test)]
mod test_ui;
