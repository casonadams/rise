use super::{ledger, link, remaining};
use crate::{
    game::Controller,
    match_state::{
        ledger::{Directive, QueueEdit},
        queues::{Job, Producer, Task},
    },
    ui::{
        hud::{cards, hud_button},
        style::{BG_PAGE, EDGE, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, sprite},
    },
};
use nsh_core::prelude::*;
use rise_core::{
    Age, EntityId, UnitKind,
    sim::{Offer, TrainingBlock},
};
use rise_render::art::Sprite;

pub(super) fn site(ctrl: Controller, site: &Producer, jobs: &[Job], age: Age) -> View {
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(location(ctrl, site));
    for &(kind, price) in &site.offers {
        row = row.child(train(ctrl, site.id, age, kind, price));
    }
    view()
        .p_2()
        .gap_2()
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgb(BG_PAGE))
        .child(row)
        .child(queue(ctrl, site, jobs, age))
}

fn location(ctrl: Controller, site: &Producer) -> View {
    let id = site.id;
    link()
        .w(px(196.))
        .py_1()
        .on_press(move || ledger::order(ctrl, Directive::Locate(id)))
        .child(sprite(site.icon, 46.))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text(site.kind.spec().label)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_sm()
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(
                    text(site.location.clone())
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                ),
        )
}

fn train(
    ctrl: Controller,
    id: EntityId,
    age: Age,
    kind: UnitKind,
    offer: Result<Offer, TrainingBlock>,
) -> View {
    let label = kind.spec_in(age).label;
    let mut details = view().gap_1().child(
        text(format!("+ {label}"))
            .text_sm()
            .text_color(rgb(TEXT_MAIN)),
    );
    details = match offer {
        Ok(offer) => details.child(cards::price(ctrl, &cards::charges(offer.cost))),
        Err(reason) => details.child(
            text(cards::training_problem(reason))
                .text_xs()
                .text_color(rgb(TEXT_MUTED)),
        ),
    };
    link()
        .py_1()
        .on_press(move || ledger::order(ctrl, Directive::Training(id, QueueEdit::Recruit(kind))))
        .opacity(if offer.is_err() { 0.67 } else { 1. })
        .child(sprite(Sprite::unit(kind, age), 40.))
        .child(details)
}

fn queue(ctrl: Controller, site: &Producer, jobs: &[Job], age: Age) -> View {
    let id = site.id;
    let job = jobs
        .iter()
        .find(|job| matches!(job.task,Task::Training(place,_) if place==id));
    let Some(&Job {
        task: Task::Training(_, kind),
        time,
    }) = job
    else {
        return view()
            .min_h(px(30.))
            .justify_center()
            .child(text("Ready to train").text_xs().text_color(rgb(TEXT_MUTED)));
    };
    let mut row = view().flex_row().flex_wrap().items_center().gap_2().child(
        text(format!(
            "{}  ·  {}",
            kind.spec_in(age).label,
            remaining(time)
        ))
        .text_sm()
        .text_color(rgb(TEXT_GOLD)),
    );
    for &unit in &site.orders {
        row = row.child(sprite(Sprite::unit(unit, age), 29.));
    }
    row = row.child(view().flex_1());
    let (title, action) = site.repeating.map_or_else(
        || {
            (
                format!("Repeat {}", kind.spec_in(age).label),
                QueueEdit::Repeat(kind),
            )
        },
        |unit| {
            (
                format!("Stop repeating {}", unit.spec_in(age).label),
                QueueEdit::Finish,
            )
        },
    );
    row = row.child(hud_button(
        text(title),
        site.repeating.is_some(),
        move || ledger::order(ctrl, Directive::Training(id, action)),
    ));
    if let Some(&last) = site.orders.last() {
        let label = format!("Cancel last {}", last.spec_in(age).label);
        row = row.child(hud_button(text(label), false, move || {
            ledger::order(ctrl, Directive::Training(id, QueueEdit::CancelLast))
        }));
    }
    row
}
