use super::style::{
    BG_PAGE, BG_PANEL, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button, sprite,
};
use crate::game::{Action, Control, Controller, Panel};
use crate::match_state::{MatchState, SaveSlot};
use nsh_core::{prelude::*, storage::Storage};
use rise_core::TICKS_PER_SECOND;
use rise_render::art::Sprite;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Load,
    Save,
}

#[derive(Clone, Copy)]
struct Book {
    ctrl: Controller,
    purpose: Purpose,
    confirm: Signal<Option<SaveSlot>>,
    revision: Signal<u64>,
}

impl Book {
    fn new(ctrl: Controller, purpose: Purpose) -> Self {
        let book = Self {
            ctrl,
            purpose,
            confirm: signal(None),
            revision: signal(0),
        };
        Storage::on_change(move |_| book.refresh());
        book
    }

    fn refresh(self) {
        self.confirm.set(None);
        self.revision.update(|n| *n = n.wrapping_add(1));
    }

    fn entries(self) -> impl IntoElement {
        dynamic(move || {
            self.revision.get();
            let mut list = view().gap_2();
            let mut empty = true;
            for slot in std::iter::once(SaveSlot::Automatic).chain(SaveSlot::MANUAL) {
                match self.purpose {
                    Purpose::Load if !slot.exists() => continue,
                    Purpose::Save if slot == SaveSlot::Automatic => continue,
                    Purpose::Load | Purpose::Save => {}
                }
                list = list.child(self.entry(slot));
                empty = false;
            }
            if empty {
                list =
                    list.child(text("No saved games on this device.").text_color(rgb(TEXT_MUTED)));
            }
            list
        })
    }

    fn entry(self, slot: SaveSlot) -> View {
        let occupied = slot.exists();
        let block = view()
            .p_3()
            .bg(rgb(BG_PAGE))
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_sm()
            .gap_2();
        if !occupied {
            return block
                .flex_row()
                .items_center()
                .child(view().flex_1().child(
                    text(format!("{}   ·   Empty", slot.label())).text_color(rgb(TEXT_MUTED)),
                ))
                .child(view().w(px(98.)).flex_row().child(button(
                    "Save",
                    Emphasis::Secondary,
                    move || {
                        self.ctrl.dispatch(Action::Session(Control::Save(slot)));
                    },
                )));
        }
        let state = slot.read();
        let resume = state.is_ok().then_some(Control::Resume(slot));
        block
            .child(description(slot, state.as_ref().ok()))
            .child(dynamic(move || {
                if self.confirm.get() == Some(slot) {
                    self.question(slot)
                } else {
                    self.options(slot, resume)
                }
            }))
    }

    fn options(self, slot: SaveSlot, resume: Option<Control>) -> View {
        let action = match self.purpose {
            Purpose::Save => "Replace",
            Purpose::Load => "Delete",
        };
        let row = view().key("options").flex_row().gap_2();
        let alternative = match (self.purpose, resume) {
            (Purpose::Load, Some(load)) => button("Load", Emphasis::Primary, move || {
                self.ctrl.dispatch(Action::Session(load))
            }),
            (Purpose::Load, None) | (Purpose::Save, _) => view().flex_1(),
        };
        row.child(alternative)
            .child(button(action, Emphasis::Secondary, move || {
                self.confirm.set(Some(slot))
            }))
    }

    fn question(self, slot: SaveSlot) -> View {
        let label = match self.purpose {
            Purpose::Save => "Replace save",
            Purpose::Load => "Delete save",
        };
        view()
            .key("confirm")
            .flex_row()
            .gap_2()
            .child(button(label, Emphasis::Secondary, move || {
                self.confirm.set(None);
                match self.purpose {
                    Purpose::Save => self.ctrl.dispatch(Action::Session(Control::Save(slot))),
                    Purpose::Load => {
                        slot.delete();
                        self.ctrl
                            .notice
                            .set(Some(format!("{} deleted.", slot.label())));
                        self.refresh();
                    }
                }
            }))
            .child(button("Cancel", Emphasis::Secondary, move || {
                self.confirm.set(None)
            }))
    }
}

fn description(slot: SaveSlot, game: Option<&MatchState>) -> View {
    let label = slot.label();
    let Some(state) = game else {
        return view().child(text(label).text_color(rgb(TEXT_GOLD))).child(
            text("Damaged or from an older version of Rise")
                .text_sm()
                .text_color(rgb(TEXT_MUTED)),
        );
    };
    let world = &state.world;
    let local = &world.factions[&state.local_faction];
    let title = world.chapter().map_or_else(
        || world.settings().landscape.label(),
        |c| crate::campaign::Brief::for_chapter(c).title,
    );
    let time = super::clock(world.tick.0 / u64::from(TICKS_PER_SECOND));
    let line = format!(
        "{}  ·  {}  ·  {time}",
        local.nation.spec().name,
        local.age.label()
    );
    let rules = if world.is_free_play() {
        format!("{}  ·  Free Play", local.name)
    } else {
        format!(
            "{}  ·  {} rules  ·  {} AI",
            local.name,
            world.settings().victory.label(),
            state.difficulty.label()
        )
    };
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(sprite(Sprite::age(local.age), 48.))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text(format!("{label}   ·   {title}"))
                        .font_family(SERIF)
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(text(line).text_sm().text_color(rgb(TEXT_MAIN)))
                .child(text(rules).text_xs().text_color(rgb(TEXT_MUTED))),
        )
}

fn heading(label: &'static str, back: impl Fn() + 'static) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view().flex_1().child(
                text(label)
                    .font_family(SERIF)
                    .text_color(rgb(TEXT_GOLD))
                    .text_size(px(24.)),
            ),
        )
        .child(
            view()
                .w(px(84.))
                .flex_row()
                .child(button("Back", Emphasis::Secondary, back)),
        )
}

pub(super) fn choose(ctrl: Controller) -> impl IntoElement {
    view()
        .gap_3()
        .child(heading("Save game", move || {
            ctrl.dispatch(Action::Session(Control::Panel(Panel::Menu)))
        }))
        .child(
            text("Manual slots stay separate from autosaves and Crown of Tides.")
                .text_sm()
                .text_color(rgb(TEXT_MUTED)),
        )
        .child(Book::new(ctrl, Purpose::Save).entries())
        .child(
            text(move || ctrl.notice.get().unwrap_or_default())
                .text_sm()
                .text_color(rgb(TEXT_GOLD)),
        )
}

pub(super) fn browse(ctrl: Controller, back: impl Fn() + 'static) -> impl IntoElement {
    view()
        .gap_3()
        .bg(rgb(BG_PANEL))
        .rounded_sm()
        .p_3()
        .child(heading("Saved games", back))
        .child(Book::new(ctrl, Purpose::Load).entries())
}
