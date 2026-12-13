mod chapters;
mod setup;
use nsh_base::input;
use nsh_core::prelude::*;
use rise_core::Nation;
use rise_net::RoomCode;
use rise_render::art::Sprite;

use super::style::{EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MUTED, button, caption, harbor, sprite};
use crate::game::{Action, Control, Controller};
use crate::identity::{save_name, saved_name};
use crate::match_state::SaveSlot;
use crate::skirmish::SoloSetup;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Play,
    Saves,
    Settings,
    FreePlay,
    Campaign,
    Join,
}

#[derive(Clone, Copy)]
struct Menu {
    ctrl: Controller,
    page: Signal<Page>,
    name: Signal<String>,
    setup: Signal<SoloSetup>,
    previous: Option<SoloSetup>,
    gallery: super::nations::Gallery,
}

impl Menu {
    fn player(self) -> String {
        let raw = self.name.get();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            "Commander".to_owned()
        } else {
            trimmed.to_owned()
        }
    }

    fn play(self) {
        self.ctrl.dispatch(Action::StartSolo {
            name: self.player(),
            setup: crate::game::Solo::Skirmish(self.setup.get()),
        });
    }
}

pub(crate) fn screen(ctrl: Controller) -> impl IntoElement {
    let previous = match SoloSetup::last_match() {
        Ok(setup) => setup,
        Err(warning) => {
            ctrl.notice.set(Some(warning.into()));
            None
        }
    };
    let mut fresh = previous.unwrap_or_else(|| SoloSetup::new(Nation::Rome));
    fresh.map = None;
    let setup = signal(fresh);
    let menu = Menu {
        ctrl,
        name: signal(saved_name()),
        setup,
        previous,
        gallery: super::nations::Gallery::new(setup),
        page: signal(Page::Play),
    };
    let draft = signal(SoloSetup::new(fresh.nation));
    let free = Menu {
        setup: draft,
        gallery: super::nations::Gallery::new(draft),
        previous: None,
        ..menu
    };
    harbor()
        .child(scroll().flex_1().child(dynamic(move || {
            let content = match menu.page.get() {
                Page::Settings => return setup::panel(menu).into_element(),
                Page::FreePlay => return setup::free_play(free).into_element(),
                Page::Play => main_menu(menu, free).into_element(),
                Page::Saves => {
                    super::saves::browse(ctrl, move || menu.page.set(Page::Play)).into_element()
                }
                Page::Campaign => chapters::page(menu).into_element(),
                Page::Join => join_room(menu).into_element(),
            };
            view()
                .min_h(|| px(window().height.0))
                .justify_center()
                .pl(|| px(left_margin()))
                .py_5()
                .child(
                    view()
                        .w(|| px(menu_width()))
                        .gap_4()
                        .child(wordmark())
                        .child(content)
                        .child(notice(ctrl)),
                )
                .into_element()
        })))
        .child(menu.gallery.layer())
        .child(free.gallery.layer())
}

fn notice(ctrl: Controller) -> Text {
    text(move || ctrl.notice.get().unwrap_or_default())
        .text_sm()
        .text_color(rgb(TEXT_GOLD))
}

fn menu_width() -> f32 {
    (window().width.0 - 36.).clamp(235., 394.)
}

fn left_margin() -> f32 {
    let width = window().width.0;
    ((width - menu_width()) * 0.5).min(width * 0.078).max(12.)
}

fn wordmark() -> impl IntoElement {
    view()
        .items_center()
        .child(native("rise.sun").key("sun").h(px(52.)).w_full())
        .child(
            text("RISE")
                .font_family(SERIF)
                .letter_spacing(|| px(menu_width() * 0.042))
                .text_size(|| px(menu_width() * 0.25))
                .text_color(rgb(0xffe4aa)),
        )
}

fn last_replay(menu: Menu) -> impl IntoElement {
    when(crate::match_state::recording::Replay::exists, move || {
        view().flex_row().child(button(
            "Watch last replay",
            Emphasis::Secondary,
            move || {
                menu.ctrl
                    .dispatch(Action::Replay(crate::game::ReplayAction::Open))
            },
        ))
    })
}

fn solo_modes(menu: Menu, free: Menu) -> View {
    view()
        .flex_row()
        .gap_2()
        .child(button("Play Solo Skirmish", Emphasis::Primary, move || {
            menu.play()
        }))
        .child(
            view()
                .flex_row()
                .w(|| px(menu_width() * 0.32))
                .child(button("Free Play", Emphasis::Secondary, move || {
                    if free.setup.get_untracked().map.is_none() {
                        free.setup
                            .update(|s| s.nation = menu.setup.get_untracked().nation);
                    }
                    setup::open(free, Page::FreePlay);
                })),
        )
}

fn main_menu(menu: Menu, free: Menu) -> impl IntoElement {
    view()
        .gap_3()
        .child(saved_games(menu))
        .child(last_replay(menu))
        .child(menu.gallery.picker())
        .child(solo_modes(menu, free))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button("Match settings", Emphasis::Secondary, move || {
                    setup::open(menu, Page::Settings)
                }))
                .child(button("Campaign", Emphasis::Secondary, move || {
                    menu.page.set(Page::Campaign)
                }))
                .child(button("Learn to play", Emphasis::Secondary, move || {
                    menu.ctrl.set_guidance(crate::game::Guidance::On);
                    menu.ctrl.dispatch(Action::StartSolo {
                        name: menu.player(),
                        setup: crate::game::Solo::Campaign(rise_core::sim::Chapter::Landfall),
                    });
                })),
        )
        .child(
            text(move || menu.setup.get().summary())
                .text_xs()
                .text_center()
                .text_color(rgb(TEXT_MUTED)),
        )
        .child(super::crown::entry(menu.ctrl))
        .child(divider("MULTIPLAYER"))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button("Host Online", Emphasis::Secondary, move || {
                    menu.ctrl.dispatch(Action::HostOnline {
                        name: menu.player(),
                        setup: menu.setup.get(),
                    })
                }))
                .child(button("Join Online", Emphasis::Secondary, move || {
                    menu.page.set(Page::Join)
                })),
        )
}

fn saved_games(menu: Menu) -> impl IntoElement {
    let row = view().flex_row().gap_2();
    let has_auto = SaveSlot::Automatic.exists();
    let mut manual = SaveSlot::MANUAL.into_iter().filter(|s| s.exists());
    let first = manual.next();
    if !has_auto && first.is_none() {
        return row;
    }
    let quick = if has_auto {
        Some((SaveSlot::Automatic, "Continue"))
    } else {
        first
            .filter(|_| manual.next().is_none())
            .map(|slot| (slot, "Load saved game"))
    };
    let mut row = row;
    if let Some((slot, label)) = quick.filter(|(slot, _)| slot.read().is_ok()) {
        row = row.child(button(label, Emphasis::Secondary, move || {
            menu.ctrl.dispatch(Action::Session(Control::Resume(slot)))
        }));
    }
    row.child(button("Saved games", Emphasis::Secondary, move || {
        menu.ctrl.notice.set(None);
        menu.page.set(Page::Saves);
    }))
}

fn divider(label: &'static str) -> impl IntoElement {
    let rule = || view().flex_1().h(px(1.)).bg(rgb(EDGE));
    view()
        .flex_row()
        .gap_3()
        .py_2()
        .items_center()
        .child(rule())
        .child(caption(label))
        .child(rule())
}

fn commander_name(menu: Menu) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(dynamic(move || {
            let setup = menu.setup.get();
            sprite(
                Sprite::capital(setup.nation, setup.settings.opening.age()),
                72.,
            )
        }))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(caption("COMMANDER NAME"))
                .child(
                    input()
                        .value(move || menu.name.get())
                        .placeholder("Commander")
                        .on_change(move |v: &str| {
                            if let Err(err) = save_name(v) {
                                menu.ctrl.notice.set(Some(err.to_string()));
                            }
                            menu.name.set(v.to_owned());
                        }),
                ),
        )
}

fn join_room(menu: Menu) -> impl IntoElement {
    let code_input = signal(String::new());
    let error = signal(String::new());
    view()
        .gap_3()
        .child(super::crown::entry(menu.ctrl))
        .child(divider("MULTIPLAYER"))
        .child(commander_name(menu))
        .child(menu.gallery.picker())
        .child(caption("ROOM CODE"))
        .child(
            input()
                .value(move || code_input.get())
                .placeholder("ABC234")
                .on_change(move |v: &str| code_input.set(v.to_owned())),
        )
        .child(
            text(move || error.get())
                .text_sm()
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button("Back", Emphasis::Secondary, move || {
                    menu.page.set(Page::Play)
                }))
                .child(button("Host Online", Emphasis::Secondary, move || {
                    menu.ctrl.dispatch(Action::HostOnline {
                        name: menu.player(),
                        setup: menu.setup.get(),
                    })
                }))
                .child(button(
                    "Join",
                    Emphasis::Primary,
                    move || match RoomCode::parse(&code_input.get()) {
                        Ok(code) => menu.ctrl.dispatch(Action::JoinOnline {
                            nation: menu.setup.get().nation,
                            name: menu.player(),
                            code,
                        }),
                        Err(e) => error.set(e.to_string()),
                    },
                )),
        )
}
