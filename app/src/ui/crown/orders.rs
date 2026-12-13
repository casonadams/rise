use super::{
    Board, CrownAction, Emphasis, Funding, House, Province, Reign, SERIF, TEXT_GOLD, TEXT_MAIN,
    TEXT_MUTED, button, caption, chart, label, panel, report, sprite,
};
use crate::{game::campaign_problem, ui::hud::price_label};
use nsh_core::prelude::*;
use rise_core::crown::{
    Decree, Dispatch, Operation, PORT_REVENUE, Rival, TRADE_REVENUE, TRUCE_SEASONS, Yield,
};
use rise_render::art::Sprite;

fn detail(message: impl Into<String>) -> Text {
    text(message.into())
        .text_size(px(13.))
        .text_color(rgb(TEXT_MUTED))
}

pub(super) fn province(board: Board, s: &Reign) -> View {
    let place = board.selected.get();
    let info = place.spec();
    let holder = s.ruler(place).map_or("Independent", |h| label(s, h));
    let ownership = format!("{}  ·  {holder}", info.terrain.label());
    let mut details = panel()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(sprite(chart::badge(s, place), 51.))
                .child(
                    view()
                        .flex_1()
                        .gap_1()
                        .child(
                            text(info.name)
                                .font_family(SERIF)
                                .text_size(px(24.))
                                .text_color(rgb(TEXT_GOLD)),
                        )
                        .child(detail(ownership)),
                ),
        )
        .child(text(benefit(place)).text_sm().text_color(rgb(TEXT_MAIN)));
    if let Some(advance) = s.threat(place) {
        let name = label(s, House::Rival(advance.rival));
        details = details.child(
            text(format!(
                "{name} moving here from {}.",
                advance.from.spec().name
            ))
            .text_sm()
            .text_color(rgb(0xffbb8a)),
        );
    }
    if s.ruler(place) == Some(House::Player) && place.home().is_none() {
        details = details.child(fortify(board, s, place));
    }
    match s.operation(place) {
        Err(block) => details = details.child(detail(campaign_problem(block))),
        Ok(op) => details = details.child(expedition(board, s, place, op)),
    }
    view()
        .gap_2()
        .child(details)
        .child(report::outlook(board, s))
}

fn benefit(p: Province) -> String {
    match p.spec().yield_kind {
        Yield::Capital(_) => "Home ports cannot change hands.".into(),
        Yield::Crown => format!(
            "Worth {} extra renown per season. Hold it with enough provinces to win early.",
            rise_core::crown::CROWN_BONUS
        ),
        Yield::Port => format!(
            "+{} coins each season. Opens a sea route to Meridian.",
            PORT_REVENUE.0
        ),
        Yield::Stores(kind, n) => format!(
            "+{n} {} at the start of every battle you lead.",
            kind.label()
        ),
    }
}

fn fortify(board: Board, s: &Reign, p: Province) -> View {
    let order = Decree::Fortify(p);
    let mut line = view().gap_1();
    if s.fortified(p) {
        return line.child(detail("Fortified. Your garrison will repel one attack."));
    }
    if s.may_decree(order).is_err() {
        return line.child(detail(format!("Need {} coins to fortify.", order.cost().0)));
    }
    line = line.child(detail("Repel one attack without ending the season."));
    line.child(view().flex_row().child(button(
        format!("Fortify  ·  {} coins", order.cost().0),
        Emphasis::Secondary,
        move || board.dispatch(CrownAction::Decree(order)),
    )))
}

fn expedition(board: Board, s: &Reign, p: Province, op: Operation) -> View {
    let funding = board.funding.get();
    let Ok(battle) = s.battle(p, Funding::Standard) else {
        return view().child(detail("No expedition is available."));
    };
    let verb = match op {
        Operation::Settle => "Take",
        Operation::Capture(_) => "Capture",
        Operation::Defend(_) => "Defend",
    };
    let info = format!(
        "{}  ·  {}  ·  vs {}",
        s.opening().age().label(),
        battle.settings.victory.label(),
        battle.enemy.spec().name
    );
    let mut group = view()
        .gap_2()
        .child(caption("LEAD A BATTLE"))
        .child(text(info).text_sm().text_color(rgb(TEXT_GOLD)))
        .child(funding_choice(board, s));
    let go = match s.battle(p, funding) {
        Ok(plan) => {
            let resources = price_label(plan.player_bonus);
            if !resources.is_empty() {
                group = group.child(detail(format!("Extra supplies  ·  {resources}")));
            }
            let fee = plan.funding.cost().0;
            let mut label = format!("{verb} {}", p.spec().name);
            if fee > 0 {
                label.push_str(&format!("  ·  {fee} coins"));
            }
            button(label, Emphasis::Primary, move || {
                board.dispatch(CrownAction::Sail(p, funding))
            })
        }
        Err(error) => view().child(detail(campaign_problem(error))),
    };
    group = group.child(view().flex_row().child(go));
    let purchase = Dispatch::Charter(p);
    if s.may_dispatch(purchase).is_ok() {
        let label = format!("Sign charter  ·  {} coins", purchase.cost().0);
        group = group
            .child(
                view()
                    .flex_row()
                    .child(button(label, Emphasis::Secondary, move || {
                        board.dispatch(CrownAction::Order(purchase))
                    })),
            )
            .child(detail(
                "A charter secures this province without a battle. Both choices end the season.",
            ));
    }
    group
}

fn funding_choice(board: Board, s: &Reign) -> View {
    let mut row = view().flex_row().gap_1();
    for option in Funding::ALL {
        let title = match option {
            Funding::Standard => "Free",
            Funding::Provisions => "Provisions",
            Funding::Patronage => "Patronage",
        };
        let selected = board.funding.get() == option;
        let emphasis = if selected {
            Emphasis::Primary
        } else {
            Emphasis::Secondary
        };
        let opacity = if s.treasury() >= option.cost() {
            1.
        } else {
            0.65
        };
        row =
            row.child(button(title, emphasis, move || board.funding.set(option)).opacity(opacity));
    }
    row
}

pub(super) fn council(board: Board, s: &Reign) -> View {
    let revenue = s.revenue().0;
    let mut tools=panel().child(caption("TREASURY"))
        .child(text(format!("{} coins   ·   +{revenue} each season",s.treasury().0)).text_color(rgb(TEXT_GOLD)))
        .child(detail("Trade to earn extra coins instead of sending an expedition. Rival armies will still move."))
        .child(view().flex_row().child(button(format!("Trade  ·  +{} coins",TRADE_REVENUE.0),Emphasis::Primary,
             move||board.dispatch(CrownAction::Order(Dispatch::Trade)))))
        .child(caption("TRUCES"))
        .child(detail(format!("Block attacks in both directions for {TRUCE_SEASONS} seasons. You can still issue orders.")));
    for opponent in Rival::ALL {
        tools = tools.child(diplomacy(board, s, opponent));
    }
    let stores = price_label(s.stores(House::Player));
    if !stores.is_empty() {
        tools = tools
            .child(caption("BATTLE SUPPLIES"))
            .child(detail(stores));
    }
    view().gap_2().child(tools).child(report::outlook(board, s))
}

fn diplomacy(board: Board, s: &Reign, opponent: Rival) -> View {
    let house = House::Rival(opponent);
    let sign = Decree::Truce(opponent);
    let entry = view()
        .gap_2()
        .flex_row()
        .items_center()
        .child(sprite(Sprite::emblem(s.nation(house)), 36.))
        .child(
            view()
                .flex_1()
                .child(text(label(s, house)).text_sm().text_color(rgb(TEXT_MAIN))),
        );
    let cost = sign.cost().0;
    let left = s.truce(opponent);
    if left > 0 {
        return entry.child(detail(format!("Peace  ·  {left} left")));
    }
    if s.may_decree(sign).is_err() {
        return entry.child(detail(format!("Need {cost} coins")));
    }
    entry.child(view().w(px(132.)).flex_row().child(button(
        format!("Sign  ·  {cost} coins"),
        Emphasis::Secondary,
        move || board.dispatch(CrownAction::Decree(sign)),
    )))
}
