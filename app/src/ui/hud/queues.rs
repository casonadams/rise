mod training;

use super::{Deck, ledger, quick_select};
use crate::{
    game::{Action, Control, Controller, Panel},
    match_state::{
        QuickSelect,
        ledger::Directive,
        queues::{Job, Task, Timing},
    },
    ui::style::{
        BG_PAGE, BG_SECONDARY, EDGE, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, caption, sprite,
    },
};
use nsh_core::prelude::*;
use rise_core::{BuildingKind, ResearchProject};
use rise_render::art::{Architecture, Sprite};

pub(super) fn open(ctrl: Controller) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Production)));
}

fn badge(task: Task, design: Architecture) -> (Sprite, &'static str) {
    match task {
        Task::Study(ResearchProject::Technology(track)) => (Sprite::research(track), track.label()),
        Task::Study(ResearchProject::AdvanceTo(goal)) => (Sprite::age(goal), goal.label()),
        Task::Study(ResearchProject::Allegiance) => {
            (design.building(BuildingKind::Watchtower), "Allegiance")
        }
        Task::Training(_, unit) => (
            Sprite::unit(unit, design.age),
            unit.spec_in(design.age).label,
        ),
        Task::Building(_, site) => (design.building(site), site.spec().label),
        Task::Vote(law) => (Sprite::seal(law), law.label()),
        Task::Wonder(kind) => (Sprite::wonder(kind), kind.spec().label),
    }
}

fn remaining(time: Timing) -> String {
    match time {
        Timing::Queued => "Queued".into(),
        Timing::Waiting => "Waiting".into(),
        Timing::Building { crew, seconds } => format!(
            "{crew} {}  ·  {seconds}s",
            if crew == 1 { "builder" } else { "builders" }
        ),
        Timing::Traveling(s) => format!("On the way  +{s}s"),
        Timing::Active(s) => format!("{s}s"),
    }
}

fn go(ctrl: Controller, task: Task) {
    match task {
        Task::Building(id, _) | Task::Training(id, _) => ledger::order(ctrl, Directive::Locate(id)),
        Task::Vote(law) => {
            ctrl.dispatch(Action::Session(Control::Panel(Panel::Council(law.seat()))))
        }
        Task::Study(_) => super::research::open(ctrl),
        Task::Wonder(_) => super::wonders::open(ctrl),
    }
}

pub(super) fn strip(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let timeline = computed(move || ctrl.hud.with(|h| (h.jobs.clone(), h.architecture())));
    dynamic(move || {
        let (jobs, design) = timeline.get();
        let width = window().width.0;
        let count = jobs.len();
        let limit = if width >= 1320. {
            3
        } else if width >= 980. {
            2
        } else {
            0
        };
        let label = if count == 0 {
            "Queues".into()
        } else {
            format!("Queues  {count}")
        };
        let mut row = view().flex_row().items_center().gap_1().child(
            link()
                .on_press(move || open(ctrl))
                .child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(when(
                    || window().width.0 >= 1150.,
                    || text("⇧P").text_xs().text_color(rgb(TEXT_MUTED)),
                )),
        );
        for job in jobs.into_iter().take(limit) {
            let (icon, name) = badge(job.task, design);
            let left = remaining(job.time);
            row = row.child(
                link()
                    .on_press(move || match job.task {
                        Task::Building(id, _) | Task::Training(id, _) => {
                            assigning.set(false);
                            quick_select(ctrl, deck, QuickSelect::Entity(id));
                        }
                        Task::Study(_) | Task::Wonder(_) | Task::Vote(_) => go(ctrl, job.task),
                    })
                    .child(sprite(icon, 19.))
                    .child(text(left.clone()).text_xs().text_color(rgb(TEXT_MAIN)))
                    .tooltip(
                        view().p_2().bg(rgb(BG_PAGE)).child(
                            text(format!("{name}  ·  {left}"))
                                .text_sm()
                                .text_color(rgb(TEXT_MAIN)),
                        ),
                    ),
            );
        }
        row
    })
}

fn link() -> View {
    view()
        .flex_row()
        .gap_1()
        .items_center()
        .px_2()
        .min_h(px(22.))
        .bg(rgb(BG_SECONDARY))
        .border_b_1()
        .border_color(rgb(EDGE))
        .rounded_sm()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x27534d)).border_color(rgb(TEXT_GOLD)))
}

pub(super) fn panel(ctrl: Controller) -> impl IntoElement {
    let agenda = computed(move || ctrl.hud.with(|h| (h.jobs.clone(), h.architecture())));
    let sites = computed(move || ctrl.ledger.with(|l| l.producers.clone()));
    view()
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap_2()
                .child(
                    text("Production")
                        .font_family(SERIF)
                        .text_size(px(26.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(view().flex_1())
                .child(ledger::back(ctrl)),
        )
        .child(stockpile(ctrl))
        .child(
            text(move || {
                ctrl.notice.get().unwrap_or_else(|| {
                    let state = if ctrl.room_code.get().is_some() {
                        "Live"
                    } else {
                        "Paused"
                    };
                    format!(
                        "{state}   ·   Select a project to manage it or a building to visit it."
                    )
                })
            })
            .text_sm()
            .text_color(rgb(TEXT_GOLD)),
        )
        .child(dynamic(move || {
            let (jobs, design) = agenda.get();
            let mut content = view()
                .gap_2()
                .child(projects(ctrl, &jobs, design))
                .child(caption("TRAINING"));
            let producers = sites.get();
            if producers.is_empty() {
                return content.child(
                    text("No active training sites.")
                        .text_sm()
                        .text_color(rgb(TEXT_MUTED)),
                );
            }
            for site in &producers {
                content = content.child(training::site(ctrl, site, &jobs, design.age));
            }
            content
        }))
}

fn stockpile(ctrl: Controller) -> View {
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .bg(rgb(BG_PAGE))
        .border_b_1()
        .border_color(rgb(EDGE));
    for resource in rise_core::ResourceKind::ALL {
        row = row.child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(sprite(Sprite::resource(resource), 22.))
                .child(
                    text(move || ctrl.hud.with(|h| h.resources.amount(resource).to_string()))
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                ),
        );
    }
    row.child(view().flex_1()).child(
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .child(sprite(Sprite::POPULATION, 22.))
            .child(
                text(move || ctrl.hud.with(|h| format!("{} / {}", h.pop_used, h.pop_cap)))
                    .text_sm()
                    .text_color(rgb(TEXT_MAIN)),
            ),
    )
}

fn projects(ctrl: Controller, jobs: &[Job], design: Architecture) -> View {
    let mut row = view().flex_row().flex_wrap().gap_2();
    for &job in jobs
        .iter()
        .filter(|job| !matches!(job.task, Task::Training(..)))
    {
        let (icon, title) = badge(job.task, design);
        row = row.child(
            link()
                .py_1()
                .on_press(move || go(ctrl, job.task))
                .child(sprite(icon, 32.))
                .child(
                    view()
                        .child(text(title).text_sm().text_color(rgb(TEXT_MAIN)))
                        .child(
                            text(remaining(job.time))
                                .text_xs()
                                .text_color(rgb(TEXT_GOLD)),
                        ),
                ),
        );
    }
    row
}
