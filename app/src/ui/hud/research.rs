mod chart;
mod details;
mod plan;

use super::{cards, hud_button};
use crate::game::{Action, Control, Controller, Panel, TacticalAction, action_problem};
use crate::match_state::{HudState, Milestone};
use crate::ui::style::{
    BG_PAGE, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button,
    caption, sprite,
};
use nsh_core::prelude::*;
use plan::{Stage, Unlock};
use rise_core::{Age, BuildingKind, ResearchOrder, ResearchProject, TICKS_PER_SECOND, TechTrack};
use rise_render::art::Sprite;

const JADE: u32 = 0x9ce8c5;
const PEACH: u32 = 0xffb489;

pub(super) fn open(ctrl: Controller) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Research)));
}

pub(super) fn completed(ctrl: Controller, goal: Milestone, title: String) -> View {
    let summary = ctrl.hud.with_untracked(|h| goal.announcement(h));
    super::progress_card(ctrl, Panel::Research, goal.icon(), title, summary)
}

pub(super) fn shortcut(ctrl: Controller) -> impl IntoElement {
    view()
        .min_w(px(130.))
        .max_w(px(168.))
        .flex_1()
        .h(px(51.))
        .flex_row()
        .items_center()
        .px_1()
        .gap_2()
        .bg(rgb(BG_SECONDARY))
        .border_1()
        .border_color(rgb(EDGE))
        .rounded_sm()
        .cursor_pointer()
        .hover(|s| s.border_color(rgb(TEXT_GOLD)))
        .on_press(move || open(ctrl))
        .child(sprite(Sprite::LIBRARY, 37.))
        .child(
            view()
                .gap_1()
                .child(text("Tech tree").text_sm().text_color(rgb(TEXT_GOLD)))
                .child(text("Shift + L").text_xs().text_color(rgb(TEXT_MUTED))),
        )
}

fn dismiss(ctrl: Controller) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield)));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Full,
    Portrait,
    Landscape,
    Short,
}

impl Layout {
    fn current() -> Self {
        let size = window();
        if size.height.0 < 608. && size.width.0 >= 648. {
            Self::Landscape
        } else if size.width.0 >= 700. {
            Self::Full
        } else if size.height.0 < 690. {
            Self::Short
        } else {
            Self::Portrait
        }
    }

    fn plan(self, ctrl: Controller, selected: Signal<Milestone>) -> View {
        let matrix = chart::matrix(ctrl, selected);
        let card = details::card(ctrl, selected, self);
        let plan = view().gap_3();
        match self {
            Self::Full | Self::Portrait => plan.child(matrix).child(card),
            Self::Short => plan.child(card).child(matrix),
            Self::Landscape => plan
                .flex_row()
                .items_start()
                .child(view().flex_1().min_w(px(0.)).child(matrix))
                .child(
                    view()
                        .w(px((window().width.0 * 0.395).min(356.)))
                        .child(card),
                ),
        }
    }
}

pub(super) fn panel(ctrl: Controller) -> impl IntoElement {
    let goal = ctrl.objective.get_untracked();
    let selected = signal(ctrl.hud.with_untracked(|h| {
        super::adviser::Step::suggest(h, goal)
            .study()
            .unwrap_or_else(|| Milestone::suggested(h))
    }));
    view()
        .gap_3()
        .child(header(ctrl))
        .child(dynamic(move || Layout::current().plan(ctrl, selected)))
        .child(queue(ctrl, selected))
        .child(when(
            move || ctrl.notice.get().is_some(),
            move || {
                text(move || ctrl.notice.get().unwrap_or_default())
                    .text_sm()
                    .text_color(rgb(PEACH))
            },
        ))
        .child(when(
            || window().height.0 < 720. || window().width.0 < 660.,
            move || hud_button(text("Back to game"), false, move || dismiss(ctrl)),
        ))
}

fn header(ctrl: Controller) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .items_center()
        .child(sprite(Sprite::LIBRARY, 40.))
        .child(
            view()
                .flex_1()
                .min_w(px(0.))
                .child(
                    text("Research")
                        .font_family(SERIF)
                        .text_size(px(25.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(
                    text(move || {
                        ctrl.hud.with(|h| {
                            let n = h.catalog.site_count(BuildingKind::Library);
                            let time = if ctrl.room_code.get().is_some() {
                                "Live"
                            } else {
                                "Paused"
                            };
                            let library = super::counted(n, "Library", "Libraries");
                            format!("{library}  ·  {time}")
                        })
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(when(
            || window().width.0 >= 740.,
            move || {
                view()
                    .flex_row()
                    .gap_3()
                    .items_center()
                    .child(key(Sprite::COMPLETE, "Complete"))
                    .child(key(Sprite::TIME, "Active"))
                    .child(key(Sprite::QUEUED, "Queued"))
            },
        ))
        .child(hud_button(text("Close"), false, move || dismiss(ctrl)))
}

fn key(icon: Sprite, label: &'static str) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .child(sprite(icon, 16.))
        .child(text(label).text_xs().text_color(rgb(TEXT_MUTED)))
}

fn queue(ctrl: Controller, selected: Signal<Milestone>) -> impl IntoElement {
    let jobs = computed(move || {
        ctrl.hud.with(|h| {
            h.research
                .iter()
                .filter_map(|(p, _)| Milestone::step(h, *p).map(|step| (*p, step)))
                .collect::<Vec<_>>()
        })
    });
    dynamic(move || {
        let mut row = view().flex_row().gap_2().items_center().flex_wrap();
        let projects = jobs.get();
        if projects.is_empty() {
            return row.child(text("Each Library works on one project at a time. Add Libraries to research in parallel.").text_sm().text_color(rgb(TEXT_MUTED)));
        }
        row = row.child(caption("LIBRARY QUEUE"));
        for (project, step) in projects {
            row = row.child(
                view()
                    .flex_row()
                    .gap_1()
                    .items_center()
                    .p_1()
                    .bg(rgb(BG_PAGE))
                    .border_1()
                    .border_color(rgb(EDGE))
                    .rounded_sm()
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(TEXT_GOLD)))
                    .on_press(move || selected.set(step))
                    .child(sprite(step.icon(), 23.))
                    .child(text(step.label()).text_sm().text_color(rgb(TEXT_MAIN)))
                    .child(
                        text(move || {
                            ctrl.hud
                                .with(|h| super::research_status(h, project).unwrap_or_default())
                        })
                        .text_xs()
                        .text_color(rgb(TEXT_GOLD)),
                    ),
            );
        }
        row
    })
}
