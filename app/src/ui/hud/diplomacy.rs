use super::{cards::price_label, hud_button};
use crate::{
    game::{Action, Control, Controller, Panel},
    match_state::{
        HudState, NationRecord,
        diplomacy::{Relation, problem},
    },
    ui::style::{
        BG_PAGE, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, accent,
        button, caption, sprite,
    },
};
use nsh_core::prelude::*;
use rise_core::{
    FactionId, ResourceKind,
    sim::{
        ANSWER_SECONDS, Accord, EnvoyBlock, EnvoyOrder, INCOME_SECONDS, PACT_SECONDS, Proposal,
        Response,
    },
};
use rise_render::art::Sprite;

const JADE: u32 = 0x94e7c4;

pub(super) fn open(ctrl: Controller) {
    if ctrl.hud.with(|h| h.standings.can_negotiate()) {
        ctrl.dispatch(Action::Session(Control::Panel(Panel::Diplomacy)));
    }
}
fn send(ctrl: Controller, order: EnvoyOrder) {
    ctrl.dispatch(Action::Session(Control::Envoy(order)));
}

pub(super) fn shortcut(ctrl: Controller) -> impl IntoElement {
    when(
        move || ctrl.hud.with(|h| h.standings.can_negotiate()),
        move || {
            super::shortcuts::tool(
                Sprite::AGREEMENT,
                text(move || {
                    ctrl.hud.with(|h| {
                        if let Some((_, relation)) = h.standings.active_talks() {
                            match relation {
                                Relation::Peace(_, t) => return format!("Peace {t}s"),
                                Relation::Offered(_, t) => return format!("Sent {t}s"),
                                Relation::Incoming(_, t, _) => return format!("Offer {t}s"),
                                Relation::Rival(_) => {}
                            }
                        }
                        "Treaties".into()
                    })
                }),
                "t",
                "Negotiate peace, trade and research agreements.",
                || super::shortcuts::SignalColor::Normal,
                move || open(ctrl),
            )
        },
    )
}

pub(super) fn invitation(ctrl: Controller) -> impl IntoElement {
    let invitation = computed(move || {
        ctrl.hud.with(|h| {
            let (nation, Relation::Incoming(proposal, left, _)) = h.standings.active_talks()?
            else {
                return None;
            };
            Some(format!(
                "{}  ·  {}  ·  {left}s  ›",
                nation.name,
                proposal.terms.label()
            ))
        })
    });
    when(
        move || invitation.get().is_some(),
        move || {
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .px_2()
                .py_1()
                .bg(rgba(0x0b2526f4))
                .border_1()
                .border_color(rgb(TEXT_GOLD))
                .rounded_sm()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(BG_SECONDARY)))
                .on_press(move || open(ctrl))
                .child(sprite(Sprite::LETTER, 25.))
                .child(
                    text(move || invitation.get().unwrap_or_default())
                        .text_sm()
                        .text_color(rgb(TEXT_GOLD)),
                )
        },
    )
}

pub(super) fn panel(ctrl: Controller) -> impl IntoElement {
    let selected = signal(
        ctrl.hud
            .with_untracked(|h| partner(h, None).map(|(n, _)| n.id)),
    );
    view().gap_3()
        .child(view().flex_row().gap_2().items_center().flex_wrap()
            .child(sprite(Sprite::BANNERS,36.))
            .child(text("Diplomacy").font_family(SERIF).text_size(px(26.)).text_color(rgb(TEXT_GOLD)))
            .child(view().flex_1())
            .child(hud_button(text("Back to map"),false,move||
                ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield))))))
        .child(text(format!("One envoy per nation. Every agreement suspends combat, capture and border damage between its signers for {PACT_SECONDS}s. You still compete for victory.")).text_sm().text_color(rgb(TEXT_MAIN)))
        .child(dynamic(move||ctrl.hud.with(|h|negotiation(ctrl,h,selected))))
        .child(when(move||ctrl.notice.get().is_some(),move||{
            text(move||ctrl.notice.get().unwrap_or_default()).text_sm().text_color(rgb(TEXT_GOLD))
        }))
}

fn partners(h: &HudState) -> impl Iterator<Item = (&NationRecord, Relation)> {
    h.standings
        .nations
        .iter()
        .filter_map(|n| n.relation.map(|r| (n, r)))
}

fn partner(h: &HudState, selected: Option<FactionId>) -> Option<(&NationRecord, Relation)> {
    h.standings
        .active_talks()
        .or_else(|| partners(h).find(|(n, _)| selected == Some(n.id)))
        .or_else(|| partners(h).find(|(_, r)| *r == Relation::Rival(None)))
        .or_else(|| partners(h).next())
}

fn negotiation(ctrl: Controller, h: &HudState, selected: Signal<Option<FactionId>>) -> View {
    let mut page = view().gap_3();
    let current = partner(h, selected.get());
    let Some((nation, relation)) = current else {
        return page.child(text("No other nations are available."));
    };
    if matches!(relation, Relation::Rival(_)) && partners(h).count() > 1 {
        let mut choices = view().flex_row().flex_wrap().gap_1();
        for (n, _) in partners(h) {
            let id = n.id;
            choices = choices.child(hud_button(
                text(n.name.clone()),
                id == nation.id,
                move || {
                    selected.set(Some(id));
                    ctrl.notice.set(None);
                },
            ));
        }
        page = page.child(choices);
    }
    page = page.child(identity(nation, relation));
    match relation {
        Relation::Rival(block) => page.child(proposals(ctrl, h, nation.id, block)),
        Relation::Peace(terms, left) => page.child(agreement(h, terms, left)),
        Relation::Offered(proposal, left) => page.child(waiting(ctrl, proposal, left)),
        Relation::Incoming(proposal, left, reason) => {
            page.child(review(ctrl, h, proposal, left, reason))
        }
    }
}

fn identity(n: &NationRecord, relation: Relation) -> View {
    let status = relation.badge().unwrap_or_else(|| "Rival".into());
    let details = format!(
        "{}  ·  {}  ·  {}% territory",
        n.age.label(),
        super::counted(n.cities, "city", "cities"),
        n.territory
    );
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .p_2()
        .rounded_sm()
        .bg(rgb(BG_SECONDARY))
        .border_l_1()
        .border_color(rgb(accent(n.id)))
        .child(sprite(Sprite::emblem(n.nation), 57.))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text(n.label())
                        .font_family(SERIF)
                        .text_size(px(19.))
                        .text_color(rgb(TEXT_MAIN)),
                )
                .child(text(details).text_size(px(13.)).text_color(rgb(TEXT_MUTED))),
        )
        .child(when(
            || window().width.0 > 570.,
            move || text(status.clone()).text_sm().text_color(rgb(JADE)),
        ))
}

fn proposals(ctrl: Controller, h: &HudState, to: FactionId, block: Option<EnvoyBlock>) -> View {
    let mut row = view().gap_2();
    if window().width.0 >= 770. {
        row = row.flex_row();
    }
    for terms in Accord::ALL {
        row = row.child(card(ctrl, h, to, terms, block));
    }
    let mut body = view().gap_2();
    if let Some(reason) = block {
        body = body.child(text(problem(reason)).text_sm().text_color(rgb(TEXT_GOLD)));
    }
    body.child(row).child(capacity(h)).child(
        text(format!("They have {ANSWER_SECONDS}s to reply. Your contribution is reserved and refunded if the offer lapses, is declined or is withdrawn."))
        .text_size(px(13.)).text_color(rgb(TEXT_MUTED)))
}

fn card(
    ctrl: Controller,
    h: &HudState,
    to: FactionId,
    terms: Accord,
    block: Option<EnvoyBlock>,
) -> View {
    let wide = window().width.0 >= 770.;
    let order = EnvoyOrder::Offer {
        recipient: to,
        terms,
    };
    let affordable = h.resources.can_afford(terms.deposit());
    let mut card = view()
        .p_3()
        .gap_2()
        .border_1()
        .border_color(rgb(EDGE))
        .rounded_sm()
        .bg(rgb(BG_PAGE));
    let mut title = view().gap_2().items_center();
    if wide {
        card = card.flex_1();
    } else {
        title = title.flex_row();
    }
    card = card
        .child(
            title
                .child(sprite(Sprite::pact(terms), if wide { 80. } else { 46. }))
                .child(
                    text(terms.label())
                        .font_family(SERIF)
                        .text_size(px(19.))
                        .text_color(rgb(TEXT_GOLD)),
                ),
        )
        .child(text(benefit(terms)).text_sm().text_color(rgb(TEXT_MAIN)));
    if wide {
        card = card.child(view().flex_1());
    }
    card = card.child(
        text(contribution(terms))
            .text_sm()
            .text_color(rgb(if affordable { JADE } else { 0xf6b78e })),
    );
    if block.is_none() {
        let label = if affordable {
            "Send offer"
        } else {
            "Missing resources"
        };
        card = card.child(hud_button(text(label), false, move || send(ctrl, order)));
    }
    card
}

fn contribution(terms: Accord) -> String {
    let price = price_label(terms.deposit());
    if price.is_empty() {
        "No contribution".into()
    } else {
        format!("Each pays {price}")
    }
}

fn benefit(terms: Accord) -> String {
    if let Some((kind, rate)) = terms.output() {
        format!(
            "Both capitals earn +{rate} {} every {INCOME_SECONDS}s.",
            kind.label()
        )
    } else {
        "Rebuild your frontier or focus on another rival.".into()
    }
}

fn capacity(h: &HudState) -> Text {
    let income = h.income[ResourceKind::Wealth as usize];
    let available = income.limit.unwrap_or(0).saturating_sub(income.earned);
    let yield_rate = Accord::Trade.output().map_or(0, |(_, n)| n);
    let extra = if yield_rate > available {
        "  ·  Trade income may be capped."
    } else {
        ""
    };
    text(format!(
        "Commerce Cap  ·  Room for {available} more Wealth per {INCOME_SECONDS}s{extra}"
    ))
    .text_size(px(13.))
    .text_color(rgb(if yield_rate > available {
        TEXT_GOLD
    } else {
        TEXT_MUTED
    }))
}

fn agreement(h: &HudState, terms: Accord, left: u32) -> View {
    let mut block = view()
        .gap_2()
        .items_center()
        .py_2()
        .child(sprite(Sprite::AGREEMENT, 72.))
        .child(caption("TREATY IN FORCE"))
        .child(
            text(format!("{}  ·  {left}s remaining", terms.label()))
                .text_center()
                .font_family(SERIF)
                .text_size(px(22.))
                .text_color(rgb(JADE)),
        )
        .child(
            text(benefit(terms))
                .text_sm()
                .text_center()
                .text_color(rgb(TEXT_MAIN)),
        );
    if terms == Accord::Trade {
        block = block.child(capacity(h));
    }
    block.child(text("Forces can cross borders safely. They resume fighting automatically when the pact expires.")
        .text_sm().text_center().text_color(rgb(TEXT_MUTED)))
}

fn waiting(ctrl: Controller, proposal: Proposal, left: u32) -> View {
    let status = if ctrl.room_code.get().is_none() {
        "Return to the map and let time run for a response."
    } else {
        "Time keeps running while this panel is open."
    };
    view()
        .gap_2()
        .items_center()
        .child(sprite(Sprite::HOURGLASS, 66.))
        .child(
            text(format!(
                "{}  ·  Awaiting reply  ·  {left}s",
                proposal.terms.label()
            ))
            .text_center()
            .text_size(px(19.))
            .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            text(status)
                .text_center()
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        )
        .child(hud_button(text("Withdraw offer"), false, move || {
            send(
                ctrl,
                EnvoyOrder::Reply {
                    proposal,
                    response: Response::Withdraw,
                },
            )
        }))
}

fn review(
    ctrl: Controller,
    h: &HudState,
    proposal: Proposal,
    left: u32,
    reason: Option<EnvoyBlock>,
) -> View {
    let terms = proposal.terms;
    let respond = move |response| send(ctrl, EnvoyOrder::Reply { proposal, response });
    let mut body = view()
        .items_center()
        .gap_2()
        .child(sprite(Sprite::pact(terms), 74.))
        .child(caption("INCOMING OFFER"))
        .child(
            text(format!("{}  ·  {left}s to reply", terms.label()))
                .text_center()
                .text_size(px(19.))
                .text_color(rgb(TEXT_GOLD)),
        )
        .child(
            text(benefit(terms))
                .text_center()
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        )
        .child(text(contribution(terms)).text_sm().text_color(rgb(JADE)));
    if terms == Accord::Trade {
        body = body.child(capacity(h));
    }
    let mut choices = view().flex_row().w_full().gap_2().child(button(
        "Decline",
        Emphasis::Secondary,
        move || respond(Response::Decline),
    ));
    if let Some(reason) = reason {
        body = body.child(text(problem(reason)).text_sm().text_color(rgb(TEXT_GOLD)));
    } else {
        choices = choices.child(button("Accept", Emphasis::Primary, move || {
            respond(Response::Accept)
        }));
    }
    body.child(choices)
}
