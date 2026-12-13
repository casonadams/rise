use super::*;

pub(super) fn card(
    ctrl: Controller,
    selected: Signal<Milestone>,
    layout: Layout,
) -> impl IntoElement {
    dynamic(move || {
        let goal = selected.get();
        let row = view().bg(rgb(BG_PAGE)).p_3().gap_3().rounded_sm();
        let summary = description(ctrl, goal);
        let links = unlocks(ctrl, selected, goal);
        let action = order(ctrl, goal);
        if layout == Layout::Full {
            return row
                .flex_row()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.))
                        .gap_2()
                        .child(summary)
                        .child(links),
                )
                .child(view().w(px(288.)).justify_center().child(action));
        }
        row.child(summary).child(action).child(links)
    })
}

fn description(ctrl: Controller, goal: Milestone) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(sprite(goal.icon(), 44.))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text(goal.label())
                        .font_family(SERIF)
                        .text_color(rgb(TEXT_GOLD))
                        .text_size(px(20.)),
                )
                .child(
                    text(move || ctrl.hud.with(|h| goal.benefit(h)))
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                ),
        )
}

fn unlocks(ctrl: Controller, selected: Signal<Milestone>, goal: Milestone) -> impl IntoElement {
    let list = computed(move || ctrl.hud.with(|h| goal.unlocks(h)));
    dynamic(move || {
        let mut row = view().flex_row().gap_1().flex_wrap();
        for unlock in list.get() {
            row = row.child(unlock_link(ctrl, selected, goal, unlock));
        }
        row
    })
}

fn unlock_link(
    ctrl: Controller,
    selected: Signal<Milestone>,
    goal: Milestone,
    unlock: Unlock,
) -> impl IntoElement {
    let detail = computed(move || ctrl.hud.with(|h| unlock.hint(goal, h)));
    let mut row = view()
        .flex_row()
        .items_center()
        .gap_1()
        .p_1()
        .rounded_sm()
        .bg(rgb(BG_SECONDARY))
        .border_1()
        .border_color(rgb(EDGE));
    if let Some(goal) = unlock.other {
        row = row
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(TEXT_GOLD)))
            .on_press(move || {
                ctrl.notice.set(None);
                selected.set(goal);
            });
    }
    row.child(sprite(unlock.icon(), 29.)).child(
        view()
            .child(text(unlock.title()).text_xs().text_color(rgb(TEXT_MAIN)))
            .child(
                text(move || detail.get())
                    .text_size(px(11.))
                    .text_color(rgb(TEXT_GOLD)),
            ),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Next {
    Done,
    Progress(ResearchProject, Milestone),
    Start(Milestone, rise_core::sim::Offer, Option<String>),
    Closed,
}

impl Next {
    fn for_goal(h: &HudState, goal: Milestone) -> Self {
        let Some(project) = goal.next_project(h) else {
            return Self::Done;
        };
        if h.winner.is_some() || h.standings.defeated {
            return Self::Closed;
        }
        let Some(step) = Milestone::step(h, project) else {
            return Self::Closed;
        };
        if h.research.iter().any(|(p, _)| *p == project) {
            return Self::Progress(project, step);
        }
        let Some(offer) = h.catalog.project(project) else {
            return Self::Closed;
        };
        Self::Start(step, offer, action_problem(h, &step.order()))
    }
}

impl Milestone {
    fn order(self) -> Action {
        match self {
            Self::Era(_) => Action::AdvanceAge,
            Self::Technology(track, _) => Action::Research(ResearchOrder::Library(track)),
        }
    }
}

fn order(ctrl: Controller, goal: Milestone) -> impl IntoElement {
    let next = computed(move || ctrl.hud.with(|h| Next::for_goal(h, goal)));
    dynamic(move || {
        let block = view().gap_2().justify_center().min_w(px(0.));
        let body = match next.get() {
            Next::Done => key(Sprite::COMPLETE, "Research complete"),
            Next::Closed => key(Sprite::LOCKED, "Research unavailable"),
            Next::Progress(project, step) => progress(ctrl, project, step),
            Next::Start(step, offer, error) => start(ctrl, step, offer, error),
        };
        block.child(body)
    })
}

fn progress(ctrl: Controller, project: ResearchProject, step: Milestone) -> View {
    view()
        .gap_2()
        .child(caption("IN THE LIBRARY"))
        .child(
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .child(sprite(Sprite::TIME, 22.))
                .child(text(step.label()).text_sm().text_color(rgb(TEXT_MAIN)))
                .child(
                    text(move || {
                        ctrl.hud
                            .with(|h| super::super::research_status(h, project).unwrap_or_default())
                    })
                    .text_sm()
                    .text_color(rgb(TEXT_GOLD)),
                ),
        )
        .child(view().flex_row().child(button(
            "Cancel and refund",
            Emphasis::Secondary,
            move || {
                ctrl.dispatch(Action::Tactical(TacticalAction::CancelResearch(project)));
            },
        )))
}

fn start(
    ctrl: Controller,
    step: Milestone,
    offer: rise_core::sim::Offer,
    error: Option<String>,
) -> View {
    let mut row = view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(caption("NEXT STEP"))
                .child(
                    text(format!("{}s", offer.ticks.div_ceil(TICKS_PER_SECOND)))
                        .text_xs()
                        .text_color(rgb(TEXT_GOLD)),
                ),
        )
        .child(cards::price(ctrl, &cards::charges(offer.cost)).flex_wrap());
    if let Some(problem) = error {
        return row
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(sprite(Sprite::LOCKED, 24.))
                    .child(text(step.label()).text_sm().text_color(rgb(TEXT_MAIN))),
            )
            .child(text(problem).text_sm().text_color(rgb(PEACH)));
    }
    row = row.child(view().flex_row().child(button(
        format!("Start {}", step.label()),
        Emphasis::Primary,
        move || {
            ctrl.dispatch(step.order());
        },
    )));
    row
}
