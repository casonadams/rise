use super::{
    Board, Emphasis, House, Reign, SERIF, Sprite, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, Tab, button,
    caption, chart, goal, label, panel, sprite,
};
use nsh_core::prelude::*;
use rise_core::crown::{Outcome, Report, Rival};

fn message(s: &Reign, event: Report) -> String {
    let name = |r| label(s, House::Rival(r));
    match event {
        Report::Chartered(p) => format!("{} signed your charter.", p.spec().name),
        Report::Traded => "Your merchants returned with coins.".into(),
        Report::Victory(p) => format!("Victory at {}.", p.spec().name),
        Report::Defeat(p) => format!("Defeat at {}.", p.spec().name),
        Report::Taken(r, p) => format!("{} took {}.", name(r), p.spec().name),
        Report::Blocked(r, p) => format!("{} could not reach {}.", name(r), p.spec().name),
        Report::Repelled(r, p) => format!(
            "Your garrison stopped the {} at {}.",
            name(r),
            p.spec().name
        ),
    }
}

fn recap(s: &Reign) -> View {
    let mut news = panel().child(caption("SEASON REPORT"));
    if s.events().is_empty() {
        return news.child(
            text("Your fleet is ready. Choose a province linked to Highcourt.")
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        );
    }
    for (index, event) in s.events().iter().copied().enumerate() {
        news = news.child(
            text(message(s, event))
                .text_sm()
                .text_color(rgb(if index == 0 { TEXT_GOLD } else { TEXT_MAIN })),
        );
    }
    news
}

pub(super) fn news(board: Board, s: &Reign) -> View {
    view()
        .gap_2()
        .child(recap(s))
        .child(outlook(board, s))
        .child(
            view()
                .flex_row()
                .child(button("Choose orders", Emphasis::Primary, move || {
                    board.tab.set(Tab::Orders)
                })),
        )
}

pub(super) fn outlook(board: Board, s: &Reign) -> View {
    let mut plans = panel().child(caption("RIVAL MOVES"));
    if let Some(holder) = s.claim() {
        let claimant = s.nation(holder).spec().name;
        plans = plans.child(
            text(format!(
                "The {claimant} will win if they hold their claim this season."
            ))
            .text_sm()
            .text_color(rgb(TEXT_GOLD)),
        );
    }
    for r in Rival::ALL {
        let house = House::Rival(r);
        let mut line = view()
            .flex_row()
            .gap_2()
            .items_center()
            .child(view().bg(rgb(chart::color(house))).w(px(3.)).h(px(30.)))
            .child(sprite(Sprite::emblem(s.nation(house)), 31.));
        if let Some(a) = s.plans().find(|a| a.rival == r) {
            let movement = format!("{}   →   {}", a.from.spec().name, a.to.spec().name);
            line = line
                .cursor_pointer()
                .hover(|l| l.bg(rgb(super::BG_SECONDARY)))
                .on_press(move || board.pick(a.to))
                .child(
                    view()
                        .flex_1()
                        .child(
                            text(label(s, house))
                                .text_size(px(12.))
                                .text_color(rgb(TEXT_MUTED)),
                        )
                        .child(text(movement).text_sm().text_color(rgb(TEXT_MAIN))),
                )
                .child(text("›").text_lg().text_color(rgb(TEXT_GOLD)));
        } else {
            line = line.child(
                text(format!("{} hold position", label(s, house)))
                    .text_sm()
                    .text_color(rgb(TEXT_MUTED)),
            );
        }
        plans = plans.child(line);
    }
    plans
}

pub(super) fn guide(board: Board, s: &Reign) -> View {
    panel().child(caption("WIN THE CROWN"))
        .child(text(goal()).text_sm().text_color(rgb(TEXT_GOLD)))
        .child(text(format!("Each province earns one renown per season. Meridian earns {} more. Equal scores at the end are a draw.",rise_core::crown::CROWN_BONUS)).text_sm().text_color(rgb(TEXT_MAIN)))
        .child(caption("PLAN A SEASON"))
        .child(text("Choose a province linked to your lands. Battle for it, buy a neutral charter, or trade in Council. Each ends the season. Claim Meridian in battle.").text_sm().text_color(rgb(TEXT_MAIN)))
        .child(text("Arrows show rival plans in order. Your order resolves first. Taking a destination blocks a rival this season. Taking the origin stops their move too.").text_sm().text_color(rgb(TEXT_MAIN)))
        .child(text("A plus marks a garrison and an exclamation mark warns of an advance. Fortify a province or arrange a truce before committing your order.").text_sm().text_color(rgb(TEXT_MAIN)))
        .child(text(format!("{} difficulty. Battles advance to Classical in season 5 and Industrial in season 9. The campaign saves automatically.",s.difficulty().label())).text_sm().text_color(rgb(TEXT_MUTED)))
        .child(view().flex_row().child(button("New campaign",Emphasis::Secondary,move||board.tab.set(Tab::Replace))))
}

pub(super) fn finale(board: Board, s: &Reign) -> View {
    let (title, story) = match s.outcome() {
        Some(Outcome::Crowned(h)) => (
            if h == House::Player {
                "Coronation"
            } else {
                "Defeat"
            },
            format!(
                "The {} kept their claim to Meridian and won the crown.",
                s.nation(h).spec().name
            ),
        ),
        Some(Outcome::Renown(h)) => (
            if h == House::Player {
                "Victory"
            } else {
                "Defeat"
            },
            format!(
                "The {} led the realms with {} renown.",
                s.nation(h).spec().name,
                s.renown(h)
            ),
        ),
        Some(Outcome::Draw) => (
            "Shared crown",
            "The leading realms ended the campaign with equal renown.".into(),
        ),
        None => return view().child(outlook(board, s)),
    };
    view()
        .gap_2()
        .child(
            panel()
                .items_center()
                .child(sprite(Sprite::VICTORY, 90.))
                .child(
                    text(title)
                        .font_family(SERIF)
                        .text_size(px(29.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(text(story).text_center().text_color(rgb(TEXT_MAIN)))
                .child(
                    text(goal())
                        .text_sm()
                        .text_center()
                        .text_color(rgb(TEXT_MUTED)),
                )
                .child(view().w_full().flex_row().child(button(
                    "New campaign",
                    Emphasis::Primary,
                    move || board.tab.set(Tab::Replace),
                ))),
        )
        .child(recap(s))
}
