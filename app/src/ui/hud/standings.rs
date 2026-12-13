mod finish;
use crate::campaign::{Brief, medal, objective_hint, progress_label};
use crate::game::{Action, Control, Controller, Panel, Solo};
use crate::match_state::{HudState, MatchReport, NationRecord};
use crate::ui::style::{
    BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button, caption, sprite,
};
use nsh_core::prelude::*;
use rise_core::sim::{
    AGE_SCORE, AID_SIZE, CITY_SCORE, CONTROL_CITIES, LAND_SCORE, RESEARCH_SCORE, SCIENCE_LIBRARIES,
    TERRITORY_THRESHOLD, Teams, VICTORY_HOLD_SECONDS, Victory, VictoryRule, WONDER_SCORE,
};
use rise_core::{MAX_TECH_LEVEL, TICKS_PER_SECOND};
use rise_render::art::Sprite;
use rise_render::history::Metric;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Standings,
    History(Metric, usize),
}

pub(super) fn report(ctrl: Controller) -> impl IntoElement {
    let settled = computed(move || {
        ctrl.hud
            .with(|h| h.winner.is_some() || h.standings.defeated)
    });
    view()
        .gap_3()
        .child(dynamic(move || {
            if settled.get() {
                finish::heading(ctrl)
            } else {
                goals_heading(ctrl)
            }
        }))
        .child(when(move || !settled.get(), move || objectives(ctrl)))
        .child(super::diplomacy::shortcut(ctrl))
        .child(when(
            move || ctrl.notice.get().is_some(),
            move || {
                text(move || ctrl.notice.get().unwrap_or_default())
                    .text_center()
                    .text_sm()
                    .text_color(rgb(TEXT_GOLD))
            },
        ))
        .child(section(ctrl))
        .child(dynamic(move || actions(ctrl, settled.get())))
}

fn section(ctrl: Controller) -> impl IntoElement {
    let selected = signal(Tab::Standings);
    let result = computed(move || ctrl.hud.with(|h| h.standings.report.clone()));
    dynamic(move || {
        let Some(report) = result.get() else {
            return rankings(ctrl).into_element();
        };
        let tabs = tabs(ctrl, selected, &report);
        let content = match selected.get() {
            Tab::Standings => view()
                .gap_3()
                .child(finish::peaks(&report, selected))
                .child(rankings(ctrl))
                .into_element(),
            Tab::History(metric, index) => {
                super::history::panel(ctrl, report, metric, index).into_element()
            }
        };
        view().gap_3().child(tabs).child(content).into_element()
    })
}

fn tabs(ctrl: Controller, selected: Signal<Tab>, report: &MatchReport) -> View {
    let free = ctrl.hud.with_untracked(|h| h.standings.free_play.is_some());
    let last = report.history.samples().len().saturating_sub(1);
    let active = selected.get();
    let tabs = view()
        .flex_wrap()
        .flex_row()
        .justify_center()
        .gap_1()
        .child(super::hud_button(
            text(if free { "Overview" } else { "Standings" }),
            active == Tab::Standings,
            move || selected.set(Tab::Standings),
        ))
        .child(super::hud_button(
            text(if free { "History" } else { "Match history" }),
            matches!(active, Tab::History(..)),
            move || selected.set(Tab::History(Metric::Prestige, last)),
        ));
    if report.replay_start.is_some() {
        tabs.child(super::hud_button(text("Watch replay"), false, move || {
            ctrl.dispatch(Action::Replay(crate::game::ReplayAction::Open))
        }))
    } else {
        tabs
    }
}

fn goals_heading(ctrl: Controller) -> View {
    let compact = window().width.0 < 540. || window().height.0 < 590.;
    let heading = text(move || ctrl.hud.with(title))
        .font_family(SERIF)
        .text_center()
        .text_size(px(if compact { 22. } else { 32. }))
        .text_color(rgb(TEXT_GOLD));
    let banner = if compact {
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .w_full()
            .child(sprite(Sprite::CHART, 30.))
            .child(view().flex_1().child(heading))
            .child(super::hud_button(text("Back"), false, move || {
                ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield)))
            }))
    } else {
        view()
            .items_center()
            .gap_2()
            .child(sprite(Sprite::CHART, 52.))
            .child(heading)
    };
    view().gap_2().items_center().child(banner).child(
        text(move || ctrl.hud.with(summary))
            .text_sm()
            .text_center()
            .text_color(rgb(TEXT_MAIN)),
    )
}

fn rankings(ctrl: Controller) -> impl IntoElement {
    let nations = computed(move || ctrl.hud.with(|h| h.standings.nations.clone()));
    view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .child(caption(
                    if ctrl.hud.with_untracked(|h| h.standings.free_play.is_some()) {
                        "YOUR NATION"
                    } else {
                        "WORLD STANDINGS"
                    },
                ))
                .child(
                    text(move || map_label(ctrl))
                        .text_xs()
                        .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(dynamic(move || {
            let mut list = view().gap_1();
            for entry in nations.get() {
                list = list.child(nation(ctrl, entry));
            }
            list
        }))
}

fn map_label(ctrl: Controller) -> String {
    if let Some((season, place)) = ctrl.hud.with(|h| h.standings.expedition) {
        return format!("Season {season}  ·  {}", place.spec().name);
    }
    if ctrl.room_code.get().is_some() {
        return String::new();
    }
    ctrl.hud.with(|h| {
        h.standings
            .map
            .map(|(landscape, number)| {
                let info = match &h.standings.free_play {
                    Some(stats) if stats.roads == 1 => "1 trade road".into(),
                    Some(stats) => format!("{} trade roads", stats.roads),
                    None => format!("{} players", h.standings.nations.len()),
                };
                format!(
                    "{}  ·  Map {}  ·  {info}",
                    landscape.label(),
                    number.label()
                )
            })
            .unwrap_or_default()
    })
}

fn title(h: &HudState) -> &'static str {
    if h.player_won {
        "Victory"
    } else if h.winner.is_some() || h.standings.defeated {
        "Defeat"
    } else if h.standings.free_play.is_some() {
        "Free Play"
    } else if let Some(chapter) = h.standings.chapter {
        Brief::for_chapter(chapter).title
    } else if h.standings.rules != VictoryRule::Standard {
        h.standings.rules.label()
    } else {
        "Paths to victory"
    }
}

fn summary(h: &HudState) -> String {
    let elapsed = h.tick / u64::from(TICKS_PER_SECOND);
    if let Some(chapter) = h.standings.chapter
        && h.player_won
    {
        format!(
            "{}  ·  {}",
            Brief::for_chapter(chapter).title,
            medal(chapter, h.tick)
        )
    } else if let (Some(winner), Some(method)) = (&h.winner, h.standings.method) {
        format!(
            "{winner} won by {}  ·  {}",
            method.label(),
            crate::ui::clock(elapsed)
        )
    } else if h.standings.defeated {
        "Your capital has fallen. Stay to watch the battle unfold.".into()
    } else if h.standings.free_play.is_some() {
        "Track an optional milestone. You can keep building after you reach it.".into()
    } else if h.standings.rules != VictoryRule::Standard {
        crate::skirmish::victory_hint(h.standings.rules)
    } else if !h.standings.objectives.is_empty() {
        "Meet all the objectives together while your capital is secure, or defeat every rival."
            .into()
    } else {
        format!(
            "Defeat all rivals or hold a goal for {} minutes with a secure capital.",
            VICTORY_HOLD_SECONDS / 60
        )
    }
}

fn objectives(ctrl: Controller) -> impl IntoElement {
    let progress = computed(move || ctrl.hud.with(|h| h.standings.objectives.clone()));
    dynamic(move || {
        let list = progress.get();
        if list.is_empty() {
            return goals(ctrl).into_element();
        }
        let mut rows = view().gap_2();
        for p in list {
            rows = rows.child(
                view()
                    .py_1()
                    .gap_1()
                    .border_b_1()
                    .border_color(rgb(EDGE))
                    .child(
                        text(progress_label(p))
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if p.complete() { 0x96dcb9 } else { TEXT_GOLD })),
                    )
                    .child(
                        text(objective_hint(p.objective))
                            .text_sm()
                            .text_color(rgb(TEXT_MAIN)),
                    ),
            );
        }
        rows.into_element()
    })
}

fn goals(ctrl: Controller) -> impl IntoElement {
    let (rule, teams, free) = ctrl.hud.with(|h| {
        (
            h.standings.rules,
            h.standings.teams,
            h.standings.free_play.is_some(),
        )
    });
    let mut rows = view().gap_1();
    if free {
        for &goal in rise_core::sim::FreePlayProgress::GOALS {
            rows = rows.child(path_row(ctrl, goal));
        }
        return rows;
    }
    if teams == Teams::TwoSides {
        rows = rows.child(goal(
            Sprite::command(rise_render::art::CommandIcon::Treaty),
            "Allies",
            text("Share vision, land and victory. Send supplies to a teammate below."),
            None,
        ));
    }
    rows = rows.child(
        text("Track a path to see the next step during play.")
            .text_sm()
            .text_color(rgb(TEXT_MUTED)),
    );
    for path in rule.paths() {
        rows = rows.child(path_row(ctrl, path));
    }
    if rule == VictoryRule::Prestige {
        let scoring = format!(
            "{CITY_SCORE} per city, {LAND_SCORE} per 1% land, {RESEARCH_SCORE} per technology level, {AGE_SCORE} per age advance and {WONDER_SCORE} per wonder point."
        );
        rows = rows.child(goal(Sprite::VICTORY, "Points", text(scoring), None));
    }
    rows
}

pub(super) fn goal_icon(path: Victory) -> Sprite {
    match path {
        Victory::Wonders => Sprite::MONUMENT,
        Victory::Science => Sprite::DISCOVERY,
        Victory::Territory => Sprite::CHART,
        Victory::Conquest => Sprite::FLAG,
        Victory::Prestige => Sprite::TIME,
        Victory::Mission => Sprite::command(rise_render::art::CommandIcon::Campaign),
    }
}

fn path_row(ctrl: Controller, path: Victory) -> View {
    let detail = match path {
        Victory::Wonders => text(move || ctrl.hud.with(super::wonders::progress)),
        Victory::Science => text(move || ctrl.hud.with(science_goal)),
        Victory::Territory => text(move || ctrl.hud.with(territory_goal)),
        Victory::Conquest => text("Breach rival capitals and move in land troops to hold them."),
        Victory::Prestige => text(move || {
            ctrl.hud
                .with(|h| h.standings.score.clone().unwrap_or_default())
        }),
        Victory::Mission => text("Complete the chapter objectives."),
    };
    goal(goal_icon(path), path.label(), detail, Some((ctrl, path)))
}

fn science_goal(h: &HudState) -> String {
    format!(
        "Reach Information  ·  Science {} / {MAX_TECH_LEVEL}  ·  {} / {SCIENCE_LIBRARIES} libraries",
        h.tech.science, h.standings.libraries
    )
}

fn territory_goal(h: &HudState) -> String {
    format!(
        "{} / {CONTROL_CITIES} secure cities  ·  {}% / {TERRITORY_THRESHOLD}% of land",
        h.standings.cities, h.standings.territory
    )
}

fn goal(
    icon: Sprite,
    label: &'static str,
    detail: Text,
    track: Option<(Controller, Victory)>,
) -> View {
    let stacked = window().width.0 < 540.;
    let container = view().py_1().gap_1().border_b_1().border_color(rgb(EDGE));
    let name = text(label)
        .font_weight(FontWeight::BOLD)
        .text_sm()
        .text_color(rgb(TEXT_GOLD));
    let mut row = view()
        .flex_row()
        .gap_2()
        .items_center()
        .child(sprite(icon, if stacked { 28. } else { 34. }))
        .child(
            if stacked {
                view().flex_1()
            } else {
                view().w(px(74.))
            }
            .child(name),
        );
    let detail = detail.text_sm().text_color(rgb(TEXT_MAIN));
    let follow = |row: View| match track {
        Some((ctrl, path)) => row.child(super::adviser::follow(ctrl, path)),
        None => row,
    };
    if stacked {
        container.child(follow(row)).child(detail)
    } else {
        row = row.child(view().flex_1().child(detail));
        container.child(follow(row))
    }
}

fn nation_labels(n: &NationRecord) -> (String, String) {
    let summary = if n.defeated {
        "Eliminated".into()
    } else {
        format!(
            "{}  ·  Cities {}  ·  Land {}%  ·  Wonders {}",
            n.age.label(),
            n.cities,
            n.territory,
            n.wonders
        )
    };
    let mut title = n.label();
    if n.affiliation == crate::match_state::Affiliation::Ally {
        title = format!("Ally   ·   {title}");
        if let Some(resource) = n.need {
            title.push_str(&format!("   ·   Low on {}", resource.label()));
        }
    }
    if let Some(relation) = n
        .relation
        .and_then(crate::match_state::diplomacy::Relation::badge)
    {
        title.push_str(&format!("   ·   {relation}"));
    }
    if let Some(score) = n.prestige {
        title.push_str(&format!("   ·   {score} pts"));
    }
    (title, summary)
}

fn nation(ctrl: Controller, n: NationRecord) -> impl IntoElement {
    let accent = crate::ui::style::accent(n.id);
    let (title, summary) = nation_labels(&n);
    let mut row = view()
        .flex_row()
        .items_center()
        .flex_wrap()
        .justify_between()
        .px_3()
        .py_2()
        .gap_1()
        .border_l_1()
        .border_color(rgb(accent))
        .bg(rgb(BG_SECONDARY))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(sprite(Sprite::emblem(n.nation), 28.))
                .child(
                    text(title)
                        .font_weight(FontWeight::BOLD)
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                ),
        )
        .child(text(summary).text_xs().text_color(rgb(TEXT_MUTED)));
    if let Some(bid) = n.bid_label().or(n.occupation) {
        row = row.child(text(bid).text_xs().text_color(rgb(TEXT_GOLD)));
    }
    let mut seat = view().gap_1().child(row);
    if !n.gifts.is_empty() {
        let mut gifts = view().flex_wrap().flex_row().items_center().gap_1().child(
            text(format!("Send {AID_SIZE}"))
                .text_xs()
                .text_color(rgb(TEXT_GOLD)),
        );
        let id = n.id;
        for resource in n.gifts {
            gifts = gifts.child(super::hud_button(
                text(resource.label()),
                n.need == Some(resource),
                move || ctrl.dispatch(Action::Session(Control::Aid(id, resource))),
            ));
        }
        seat = seat.child(gifts);
    }
    seat
}

pub(super) fn return_button(ctrl: Controller) -> View {
    button("Campaign map", Emphasis::Primary, move || {
        ctrl.dispatch(Action::Crown(crate::game::CrownAction::Return))
    })
}

fn actions(ctrl: Controller, settled: bool) -> impl IntoElement {
    let mut row = view().flex_row().flex_wrap().gap_2().child(button(
        if settled {
            "Battlefield"
        } else {
            "Back to map"
        },
        Emphasis::Secondary,
        move || ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield))),
    ));
    if settled {
        if ctrl.hud.with(|h| h.standings.expedition.is_some()) {
            return row.child(return_button(ctrl));
        }
        let next = ctrl.hud.with(|h| {
            h.standings
                .chapter
                .filter(|_| h.player_won)
                .and_then(|c| c.next())
                .zip(h.winner.clone())
        });
        if let Some((chapter, name)) = next {
            row = row.child(button("Next chapter", Emphasis::Primary, move || {
                ctrl.dispatch(Action::StartSolo {
                    name: name.clone(),
                    setup: Solo::Campaign(chapter),
                })
            }));
        } else if ctrl.room_code.get().is_none() {
            row = row.child(button("Rematch", Emphasis::Primary, move || {
                ctrl.dispatch(Action::Session(Control::Rematch))
            }));
        }
        row.child(button("Main menu", Emphasis::Secondary, move || {
            ctrl.dispatch(Action::Leave)
        }))
    } else {
        row.child(button("How to play", Emphasis::Secondary, move || {
            ctrl.dispatch(Action::Session(Control::Panel(Panel::Guide)))
        }))
    }
}
