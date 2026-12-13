use super::hud_button;
use crate::game::{Action, Control, Controller, Panel};
use crate::match_state::HudState;
use crate::ui::style::{
    BG_PAGE, BG_SECONDARY, EDGE, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, caption, sprite,
};
use nsh_core::prelude::*;
use rise_core::{
    ResourceKind, TICKS_PER_SECOND,
    sim::{CouncilBlock, CouncilOrder, Law, Seat},
};
use rise_render::art::{CommandIcon, Sprite};

const JADE: u32 = 0x91e6bf;
const AMBER: u32 = 0xffb77a;

fn select(ctrl: Controller, seat: Seat) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Council(seat))));
}

fn debate(ctrl: Controller, order: CouncilOrder) {
    ctrl.dispatch(Action::Session(Control::Council(order)));
}

pub(super) fn open(ctrl: Controller) {
    let seat = ctrl.hud.with(|h| {
        if let Some(bill) = h.council.pending() {
            return bill.law.seat();
        }
        if h.council.active(Seat::Reform).is_none()
            && h.seat_blocks[Seat::Reform as usize].is_none()
        {
            Seat::Reform
        } else {
            Seat::Charter
        }
    });
    select(ctrl, seat);
}

pub(super) fn shortcut(ctrl: Controller) -> impl IntoElement {
    super::shortcuts::tool(
        Sprite::command(CommandIcon::Treaty),
        text(move || {
            ctrl.hud.with(|h| {
                h.council.pending().map_or_else(
                    || "Council".into(),
                    |bill| format!("Vote {}s", bill.remaining.div_ceil(TICKS_PER_SECOND)),
                )
            })
        }),
        "y",
        "Choose laws for your nation and follow votes in the council.",
        || super::shortcuts::SignalColor::Normal,
        move || open(ctrl),
    )
}

pub(super) fn status(ctrl: Controller) -> impl IntoElement {
    let update = computed(move || {
        ctrl.hud.with(|h| {
            let current = h
                .council
                .active(Seat::Reform)
                .or(h.council.active(Seat::Charter));
            let mark = current.map_or(Sprite::command(CommandIcon::Treaty), Sprite::seal);
            let line = if let Some(bill) = h.council.pending() {
                format!("Vote in {}s", bill.remaining.div_ceil(TICKS_PER_SECOND))
            } else if Seat::ALL
                .into_iter()
                .any(|s| h.council.active(s).is_none() && h.seat_blocks[s as usize].is_none())
            {
                "Choose a law".into()
            } else {
                current.map_or_else(|| requirement(Seat::Charter), |l| l.label().into())
            };
            (mark, line)
        })
    });
    dynamic(move || {
        let (mark, line) = update.get();
        view()
            .min_w(px(155.))
            .max_w(px(190.))
            .flex_1()
            .h(px(51.))
            .flex_row()
            .items_center()
            .px_1()
            .gap_1()
            .rounded_sm()
            .bg(rgb(BG_SECONDARY))
            .border_1()
            .border_color(rgb(EDGE))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(TEXT_GOLD)))
            .on_press(move || open(ctrl))
            .child(sprite(mark, 39.))
            .child(
                view()
                    .gap_1()
                    .child(caption("COUNCIL  Y"))
                    .child(text(line).text_size(px(12.)).text_color(rgb(TEXT_MAIN))),
            )
    })
}

pub(super) fn panel(ctrl: Controller, seat: Seat) -> impl IntoElement {
    view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text("National Council")
                        .font_family(SERIF)
                        .text_size(px(26.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(view().flex_1())
                .child(hud_button(text("Back to map"), false, move || {
                    ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield)));
                })),
        )
        .child(dynamic(move || ctrl.hud.with(|h| tabs(ctrl, h, seat))))
        .child(dynamic(move || ctrl.hud.with(|h| terms(h, seat))))
        .child(dynamic(move || ctrl.hud.with(|h| proposals(ctrl, h, seat))))
        .child(dynamic(move || ctrl.hud.with(|h| voting(ctrl, h, seat))))
}

fn tabs(ctrl: Controller, h: &HudState, selected: Seat) -> View {
    let mut bar = view().flex_row().gap_2();
    for seat in Seat::ALL {
        let law = h.council.active(seat);
        let edge = if seat == selected { TEXT_GOLD } else { EDGE };
        let surface = if seat == selected {
            0x30554f
        } else {
            BG_SECONDARY
        };
        let mut tab = view()
            .flex_1()
            .flex_row()
            .items_center()
            .justify_center()
            .py_2()
            .px_1()
            .gap_2()
            .rounded_sm()
            .border_1()
            .bg(rgb(surface))
            .border_color(rgb(edge))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(TEXT_GOLD)))
            .on_press(move || select(ctrl, seat));
        if window().width.0 > 490. {
            let icon = match seat {
                Seat::Charter => CommandIcon::Treaty,
                Seat::Reform => CommandIcon::Journal,
            };
            tab = tab.child(sprite(law.map_or(Sprite::command(icon), Sprite::seal), 38.));
        }
        let detail = law.map_or_else(|| requirement(seat), |l| l.label().into());
        bar = bar.child(
            tab.child(
                view()
                    .items_center()
                    .child(
                        text(seat.title())
                            .font_family(SERIF)
                            .text_size(px(19.))
                            .text_color(rgb(TEXT_GOLD)),
                    )
                    .child(
                        text(detail)
                            .text_center()
                            .text_size(px(12.))
                            .text_color(rgb(TEXT_MAIN)),
                    ),
            ),
        );
    }
    bar
}

fn requirement(seat: Seat) -> String {
    let (age, level) = seat.requirements();
    let name = if window().width.0 < 360. {
        age.label().trim_end_matches(" Age")
    } else {
        age.label()
    };
    format!("{name} · Civic {level}")
}

fn terms(h: &HudState, seat: Seat) -> View {
    let terms = h.council.price(seat);
    let mut bar = view().flex_row().flex_wrap().items_center().gap_2().py_1();
    let action = if h.council.active(seat).is_some() {
        "Replace"
    } else {
        "Adopt"
    };
    bar = bar.child(
        text(format!("{action} a {}", seat.title().to_lowercase()))
            .text_sm()
            .text_color(rgb(TEXT_MAIN)),
    );
    for kind in [ResourceKind::Wealth, ResourceKind::Knowledge] {
        let cost = terms.cost.amount(kind);
        let color = if h.resources.amount(kind) < cost {
            AMBER
        } else {
            TEXT_GOLD
        };
        bar = bar.child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(sprite(Sprite::resource(kind), 22.))
                .child(
                    text(format!("{cost} {}", kind.label()))
                        .text_size(px(13.))
                        .text_color(rgb(color)),
                ),
        );
    }
    let seconds = terms.ticks.div_ceil(TICKS_PER_SECOND);
    bar.child(
        text(format!("·  {seconds}s vote"))
            .text_size(px(13.))
            .text_color(rgb(TEXT_MUTED)),
    )
}

fn proposals(ctrl: Controller, h: &HudState, seat: Seat) -> View {
    let mut list = view().gap_2();
    if window().width.0 >= 765. {
        list = list.flex_row();
    }
    for law in seat.options() {
        list = list.child(card(ctrl, h, law));
    }
    list
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    InForce,
    Voting,
    Replace,
    Propose,
    Shortfall,
    InSession,
    Locked,
}

impl Choice {
    fn for_law(h: &HudState, law: Law) -> Self {
        let seat = law.seat();
        if h.council.has(law) {
            return Self::InForce;
        }
        if let Some(bill) = h.council.pending() {
            return if bill.law == law {
                Self::Voting
            } else {
                Self::InSession
            };
        }
        if h.seat_blocks[seat as usize].is_some() || h.winner.is_some() {
            return Self::Locked;
        }
        if !h.resources.can_afford(h.council.price(seat).cost) {
            return Self::Shortfall;
        }
        if h.council.active(seat).is_some() {
            Self::Replace
        } else {
            Self::Propose
        }
    }
}

fn card(ctrl: Controller, h: &HudState, law: Law) -> View {
    let choice = Choice::for_law(h, law);
    let (edge, surface) = match choice {
        Choice::InForce => (JADE, 0x173b34),
        Choice::Voting => (TEXT_GOLD, 0x393727),
        Choice::Propose
        | Choice::Replace
        | Choice::Shortfall
        | Choice::InSession
        | Choice::Locked => (EDGE, BG_PAGE),
    };
    let mut tile = view()
        .p_2()
        .gap_2()
        .rounded_sm()
        .border_1()
        .border_color(rgb(edge))
        .bg(rgb(surface));
    if matches!(
        choice,
        Choice::Replace | Choice::Propose | Choice::Shortfall
    ) {
        tile = tile
            .cursor_pointer()
            .hover(|s| s.bg(rgb(BG_SECONDARY)).border_color(rgb(TEXT_GOLD)))
            .on_press(move || debate(ctrl, CouncilOrder::Propose(law)));
    }
    let wide = window().width.0 >= 765.;
    let mut body = view().flex_1().gap_2();
    let mut title = text(law.label())
        .font_family(SERIF)
        .text_size(px(18.))
        .text_color(rgb(TEXT_GOLD));
    let mut description = text(effect(law))
        .text_size(px(13.))
        .text_color(rgb(TEXT_MAIN));
    if wide {
        tile = tile.flex_1().items_center();
        title = title.text_center();
        description = description.text_center();
        body = body.w_full().items_center();
    } else {
        tile = tile.flex_row().items_center();
    }
    let size = if wide && window().height.0 < 540. {
        64.
    } else if wide {
        136.
    } else if window().width.0 > 359. {
        88.
    } else {
        55.
    };
    let mut body = body.child(title).child(description);
    if wide {
        body = body.child(view().flex_1());
    }
    tile.child(sprite(Sprite::law(law), size))
        .child(body.child(decision(choice)))
}

fn decision(choice: Choice) -> View {
    let (name, ink, bg) = match choice {
        Choice::InForce => ("✓  In force", JADE, 0x224940),
        Choice::Voting => ("Voting", TEXT_GOLD, 0x504535),
        Choice::Replace => ("Replace", BG_PAGE, TEXT_GOLD),
        Choice::Propose => ("Propose", BG_PAGE, TEXT_GOLD),
        Choice::Shortfall => ("Need funds", AMBER, BG_SECONDARY),
        Choice::InSession => ("In session", TEXT_MUTED, BG_SECONDARY),
        Choice::Locked => ("Locked", TEXT_MUTED, BG_SECONDARY),
    };
    view()
        .w_full()
        .items_center()
        .py_1()
        .rounded_sm()
        .bg(rgb(bg))
        .child(
            text(name)
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ink)),
        )
}

fn voting(ctrl: Controller, h: &HudState, seat: Seat) -> View {
    let mut footer = view().flex_row().flex_wrap().items_center().gap_2();
    let message = if let Some(bill) = h.council.pending() {
        let seconds = bill.remaining.div_ceil(TICKS_PER_SECOND);
        footer = footer.child(hud_button(text("Withdraw"), false, move || {
            debate(ctrl, CouncilOrder::Withdraw)
        }));
        if h.seat_blocks[seat as usize] == Some(CouncilBlock::Capital) {
            "Vote suspended. Reclaim your capital to continue.".into()
        } else {
            format!(
                "{} · {seconds}s left. Withdraw for a full refund.",
                bill.law.label()
            )
        }
    } else {
        match h.seat_blocks[seat as usize] {
            Some(CouncilBlock::Capital) => "Reclaim your capital to convene the council.".into(),
            Some(CouncilBlock::Locked) => format!(
                "Requires {}. Research both at a Library.",
                requirement(seat)
            ),
            Some(CouncilBlock::NoCharter) => "Adopt a charter to unlock reforms.".into(),
            Some(CouncilBlock::Active | CouncilBlock::InSession) | None => {
                if h.council.active(seat).is_some() {
                    "Your current law stays in force until its replacement passes.".into()
                } else {
                    "Choose one law. Replacing it later takes twice the time and resources.".into()
                }
            }
        }
    };
    let status = if ctrl.room_code.get().is_some() {
        "Live"
    } else {
        "Paused"
    };
    let hint = ctrl.notice.get().unwrap_or(message);
    footer.child(
        text(format!("{status}  ·  {hint}"))
            .flex_1()
            .text_size(px(13.))
            .text_color(rgb(TEXT_GOLD)),
    )
}

fn effect(law: Law) -> String {
    match law {
        Law::FreeCities => format!(
            "+{} city limit and +{} border radius. Found cities for {}% less.",
            Law::CITY_BONUS,
            Law::BORDER_BONUS,
            Law::CITY_DISCOUNT
        ),
        Law::MerchantLeague => format!("Raise every Commerce limit by {}%.", Law::CAP_BONUS),
        Law::ScholarsCourt => format!(
            "New technologies and ages take {}% less time to research.",
            Law::STUDY_REDUCTION
        ),
        Law::RoyalGuard => format!(
            "+{} population. −{}% training time. Barracks recruits cost {}% less.",
            Law::POPULATION_BONUS,
            Law::TRAINING_REDUCTION,
            Law::RECRUIT_DISCOUNT
        ),
        Law::RailNetwork => format!(
            "Land units move {}% faster inside your borders.",
            Law::RAIL_BONUS
        ),
        Law::TradeBanks => format!(
            "+{}% steady income from caravans, trade ships and rare goods.",
            Law::TRADE_BONUS
        ),
        Law::PublicWorks => format!(
            "All buildings except wonders cost {}% less.",
            Law::BUILD_DISCOUNT
        ),
        Law::PublicSchools => format!(
            "New technologies and ages cost {}% less.",
            Law::STUDY_DISCOUNT
        ),
    }
}
