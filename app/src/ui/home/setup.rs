mod chart;
mod roster;

use super::{Menu, Page};
use crate::{
    skirmish::{MapNumber, SoloSetup},
    ui::style::{BG_PANEL, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, button, caption, sprite},
};
use nsh_core::prelude::*;
use rise_render::art::Sprite;

fn environment(s: Signal<SoloSetup>) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .child(picker(
            "LANDSCAPE",
            move || s.get().settings.landscape.label().into(),
            move || s.update(|v| v.settings.landscape = v.settings.landscape.next()),
        ))
        .child(picker(
            "STARTING AGE",
            move || s.get().settings.opening.age().label().into(),
            move || s.update(|v| v.settings.opening = v.settings.opening.next()),
        ))
}

fn rule_pickers(setup: Signal<SoloSetup>) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .child(picker(
            "ALLIANCES",
            move || setup.get().settings.teams.label().into(),
            move || setup.update(SoloSetup::cycle_teams),
        ))
        .child(picker(
            "VICTORY",
            move || setup.get().settings.victory.label().into(),
            move || setup.update(|s| s.settings.victory = s.settings.victory.next()),
        ))
}

fn picker(
    label: &'static str,
    choice: impl Fn() -> String + 'static,
    select: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_1()
        .px_3()
        .py_2()
        .gap_1()
        .bg(rgb(BG_PANEL))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded_sm()
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(TEXT_GOLD)))
        .on_press(select)
        .child(caption(label))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(text(choice).text_sm().text_color(rgb(TEXT_MAIN)))
                .child(text("›").text_lg().text_color(rgb(TEXT_GOLD))),
        )
}

pub(super) fn open(menu: Menu, page: Page) {
    if menu.setup.get_untracked().map.is_none() {
        match MapNumber::roll() {
            Ok(number) => menu.setup.update(|s| s.map = Some(number)),
            Err(e) => {
                menu.ctrl.notice.set(Some(e.to_string()));
                return;
            }
        }
    }
    menu.ctrl.notice.set(None);
    menu.page.set(page);
}

fn wide() -> bool {
    window().width.0 >= 840.
}

fn map_input(menu: Menu) -> Signal<String> {
    signal(
        menu.setup
            .get_untracked()
            .map
            .map_or_else(String::new, MapNumber::label),
    )
}

fn frame(menu: Menu, card: View, width: f32) -> View {
    view()
        .key("setup")
        .min_h(|| px(window().height.0))
        .items_center()
        .justify_center()
        .py_3()
        .bg(rgba(0x0314178c))
        .child(
            card.w(move || px((window().width.0 - 24.).min(if wide() { width } else { 512. })))
                .p_3()
                .gap_3()
                .rounded_md()
                .border_1()
                .border_color(rgb(EDGE))
                .bg(rgba(0x071c21fa))
                .child(when(
                    move || menu.ctrl.notice.get().is_some(),
                    move || super::notice(menu.ctrl),
                )),
        )
}

pub(super) fn panel(menu: Menu) -> View {
    let input = map_input(menu);
    let roster = roster::Table::new(menu.setup);
    let card = view()
        .child(header(menu, input, roster))
        .child(when(|| !wide(), move || presets(menu, roster, input)))
        .child(dynamic(move || {
            let mut body = view().gap_4();
            if wide() {
                body = body.flex_row();
            }
            body.child(chart::map(menu, input, roster))
                .child(controls(menu.setup, roster))
        }))
        .child(when(|| !wide(), move || actions(menu, input)));
    frame(menu, card, 960.)
}

pub(super) fn free_play(menu: Menu) -> View {
    let input = map_input(menu);
    let heading = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(sprite(Sprite::CHART, 46.))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text("Free Play")
                        .font_family(SERIF)
                        .text_size(px(27.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(
                    text("Build at your own pace. No opponents or time limit.")
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                ),
        );
    let play = button("Start building", Emphasis::Primary, move || {
        if let Some(map) = valid_map(menu, input) {
            menu.ctrl.dispatch(crate::game::Action::StartSolo {
                name: menu.player(),
                setup: crate::game::Solo::FreePlay(menu.setup.get_untracked().free_play(map)),
            });
        }
    });
    let card = view()
        .child(heading)
        .child(dynamic(move || free_play_setup(menu, input)))
        .child(view().flex_row().gap_2().child(back(menu)).child(play));
    frame(menu, card, 810.)
}

fn free_play_setup(menu: Menu, input: Signal<String>) -> View {
    let mut controls = view()
        .gap_3()
        .justify_center()
        .child(menu.gallery.picker())
        .child(environment(menu.setup))
        .child(chart::number_field(menu, input));
    let goals =
        "Open Goals to track Territory, Science or Wonders. Keep building after every milestone.";
    controls = controls.child(text(goals).text_sm().text_color(rgb(TEXT_MAIN)));
    let map = chart::land(menu.setup, None);
    let body = view().gap_4();
    if wide() {
        body.flex_row().child(map).child(controls.flex_1())
    } else {
        body.child(controls).child(map)
    }
}

fn presets(menu: Menu, roster: roster::Table, input: Signal<String>) -> View {
    let restore = move |plan: SoloSetup| {
        menu.ctrl.notice.set(None);
        if let Some(number) = plan.map {
            input.set(number.label());
        }
        roster.replace(plan);
    };
    let mut row = view().flex_row().gap_2();
    if let Some(previous) = menu.previous {
        row = row.child(button("Last match", Emphasis::Secondary, move || {
            restore(previous)
        }));
    }
    row.child(button("Defaults", Emphasis::Secondary, move || {
        let current = menu.setup.get_untracked();
        let mut defaults = SoloSetup::new(current.nation);
        defaults.map = current.map;
        restore(defaults);
    }))
}

fn header(menu: Menu, input: Signal<String>, roster: roster::Table) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .border_b_1()
        .border_color(rgb(EDGE))
        .pb_2()
        .child(sprite(Sprite::COMPASS, 50.))
        .child(
            text("Skirmish")
                .font_family(SERIF)
                .text_size(px(27.))
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(view().flex_1())
        .child(when(wide, move || {
            presets(menu, roster, input).w(px(if menu.previous.is_some() { 220. } else { 107. }))
        }))
        .child(dynamic(move || {
            if wide() {
                actions(menu, input).w(px(329.))
            } else {
                view().flex_row().w(px(76.)).child(back(menu))
            }
        }))
}

fn back(menu: Menu) -> View {
    button("Back", Emphasis::Secondary, move || {
        menu.ctrl.notice.set(None);
        menu.page.set(Page::Play);
    })
}

fn valid_map(menu: Menu, input: Signal<String>) -> Option<MapNumber> {
    let map = MapNumber::read(&input.get_untracked());
    if map.is_none() {
        menu.ctrl.notice.set(Some(
            "Enter a map number from 0 to 999999, or roll a new map.".into(),
        ));
    }
    map
}

fn actions(menu: Menu, input: Signal<String>) -> View {
    view().flex_row().gap_2().child(back(menu)).child(button(
        "Start match",
        Emphasis::Primary,
        move || {
            if valid_map(menu, input).is_some() {
                menu.play();
            }
        },
    ))
}

fn controls(s: Signal<SoloSetup>, roster: roster::Table) -> View {
    let mut section = view().gap_2();
    if wide() {
        section = section.flex_1();
    }
    section
        .child(when(|| !wide(), move || roster.list()))
        .child(roster.picker())
        .child(environment(s))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(picker(
                    "PLAYERS",
                    move || s.get().lineup(),
                    move || roster.resize(),
                ))
                .child(picker(
                    "DIFFICULTY",
                    move || s.get().difficulty.label().into(),
                    move || s.update(|v| v.difficulty = v.difficulty.next()),
                )),
        )
        .child(rule_pickers(s))
        .child(when(wide, move || roster.list()))
}
