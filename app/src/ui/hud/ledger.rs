use super::{cards, economy, hud_button};
use crate::game::{Action, Control, Controller, Panel};
use crate::match_state::{
    BuildChoice, HudState, building_requirement,
    ledger::{CityAccount, Contributor, Directive, Ledger},
};
use crate::ui::style::{
    BG_PAGE, BG_SECONDARY, EDGE, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, caption, sprite,
};
use nsh_core::prelude::*;
use rise_core::{
    BuildingKind, EntityId, ResearchProject, ResourceKind, TechTrack,
    sim::{INCOME_SECONDS, SupplyRate},
};
use rise_render::art::Sprite;

const JADE: u32 = 0x8ee4bd;
const AMBER: u32 = 0xffb77a;

pub(super) fn order(ctrl: Controller, directive: Directive) {
    ctrl.dispatch(Action::Session(Control::Economy(directive)));
}

pub(super) fn panel(ctrl: Controller, resource: ResourceKind) -> impl IntoElement {
    view()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text("Economy")
                        .font_family(SERIF)
                        .text_size(px(26.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(view().flex_1())
                .child(back(ctrl)),
        )
        .child(dynamic(move || tabs(ctrl, resource)))
        .child(dynamic(move || {
            ctrl.hud.with(|h| summary(ctrl, h, resource))
        }))
        .child(
            text(move || {
                ctrl.notice.get().unwrap_or_else(|| {
                    let status = if ctrl.room_code.get().is_some() {
                        "Live"
                    } else {
                        "Paused"
                    };
                    let idle = ctrl.hud.with(|h| h.idle_citizens);
                    format!("{status}  ·  {idle} idle citizens  ·  Select a name to visit.")
                })
            })
            .text_size(px(13.))
            .text_color(rgb(TEXT_GOLD)),
        )
        .child(dynamic(move || {
            ctrl.ledger.with(|ledger| accounts(ctrl, resource, ledger))
        }))
}

pub(super) fn back(ctrl: Controller) -> impl IntoElement {
    hud_button(text("Back to map"), false, move || {
        ctrl.dispatch(Action::Session(Control::Panel(Panel::Battlefield)))
    })
}

fn tabs(ctrl: Controller, current: ResourceKind) -> View {
    let mut row = view().flex_row().gap_1();
    let wide = window().width.0 > 687.;
    for kind in ResourceKind::ALL {
        let selected = kind == current;
        let mut tab = view()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_1()
            .h(px(if wide { 43. } else { 36. }))
            .border_1()
            .border_color(rgb(if selected { TEXT_GOLD } else { EDGE }))
            .bg(rgb(if selected { 0x30554f } else { BG_SECONDARY }))
            .rounded_sm()
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(TEXT_GOLD)))
            .on_press(move || economy::open(ctrl, kind))
            .child(sprite(Sprite::resource(kind), 25.));
        if wide {
            tab = tab.flex_row().child(
                text(kind.label())
                    .text_size(px(12.))
                    .text_color(rgb(TEXT_MAIN)),
            );
        }
        row = row.child(tab);
    }
    row
}

fn summary(ctrl: Controller, h: &HudState, kind: ResourceKind) -> View {
    let income = h.income[kind as usize];
    let regular = ctrl.ledger.with(Ledger::regular_income);
    let mut body=view().gap_2().p_3().bg(rgb(BG_PAGE))
        .child(view().flex_row().flex_wrap().items_center().gap_2()
            .child(sprite(Sprite::resource(kind),32.))
            .child(text(format!("{} {}",h.resources.amount(kind),kind.label()))
                .text_color(rgb(TEXT_MAIN)).font_family(SERIF).text_size(px(21.)))
            .child(text(format!("+{} over the last {INCOME_SECONDS}s",income.earned)).text_sm().text_color(rgb(JADE))))
        .child(text(format!("+{regular} every {INCOME_SECONDS}s from current producers, before limits and gathering."))
            .text_size(px(13.)).text_color(rgb(TEXT_MUTED)));
    if let Some(limit) = income.limit {
        let full = income.withheld > 0 || income.capped;
        let color = if full { AMBER } else { JADE };
        let left = if income.withheld > 0 {
            format!("  ·  {} held back", income.withheld)
        } else {
            String::new()
        };
        let width = (window().width.0.min(816.) - 95.).max(60.);
        body = body
            .child(
                view().bg(rgb(BG_SECONDARY)).h(px(4.)).child(
                    view()
                        .bg(rgb(color))
                        .w(px(width * (income.earned as f32 / limit as f32).min(1.)))
                        .h(px(4.)),
                ),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        text(format!(
                            "Commerce Cap  ·  {} / {limit}{left}",
                            income.earned
                        ))
                        .text_sm()
                        .text_color(rgb(color)),
                    )
                    .child(commerce(ctrl, h)),
            );
    } else {
        body = body.child(
            text("Knowledge has no Commerce Cap.")
                .text_sm()
                .text_color(rgb(JADE)),
        );
    }
    body
}

fn commerce(ctrl: Controller, h: &HudState) -> View {
    let project = ResearchProject::Technology(TechTrack::Commerce);
    let mut controls = view().flex_row().items_center().gap_2().flex_wrap();
    if h.research.iter().any(|(job, _)| *job == project) {
        return controls.child(small("Commerce research queued"));
    }
    if !h.catalog.has(BuildingKind::Library) {
        return controls.child(small("Build a Library to research Commerce"));
    }
    if let Some(next) = ctrl.ledger.with(|l| l.next_limit)
        && let Some(offer) = h.catalog.project(project)
    {
        controls = controls
            .child(action(
                ctrl,
                format!("Raise cap to {next}"),
                Directive::Commerce,
            ))
            .child(small(cards::price_label(offer.cost)));
    }
    controls
}

fn small(label: impl Into<String>) -> Text {
    text(label.into())
        .text_size(px(12.))
        .text_color(rgb(TEXT_MUTED))
}

fn action(ctrl: Controller, label: impl Into<String>, directive: Directive) -> impl IntoElement {
    hud_button(text(label.into()), false, move || order(ctrl, directive))
}

fn accounts(ctrl: Controller, resource: ResourceKind, ledger: &Ledger) -> View {
    let mut list = view().gap_2();
    let total = ledger.regular_income();
    for city in &ledger.cities {
        let mut entry = view()
            .gap_2()
            .p_2()
            .bg(rgb(BG_PAGE))
            .child(city_heading(ctrl, city, resource));
        for source in ledger
            .sources
            .iter()
            .filter(|s| s.source.district == Some(city.id))
        {
            entry = entry.child(producer(ctrl, source, total));
        }
        if city.district.is_some() {
            entry = entry.child(improvement(ctrl, city));
        }
        list = list.child(entry);
    }
    let mut outside = ledger
        .sources
        .iter()
        .filter(|s| s.source.district.is_none())
        .peekable();
    if outside.peek().is_some() {
        let mut more = view()
            .gap_2()
            .p_2()
            .bg(rgb(BG_PAGE))
            .child(caption("OTHER PRODUCERS"));
        for source in outside {
            more = more.child(producer(ctrl, source, total));
        }
        list = list.child(more);
    }
    list = list.child(small(guidance(resource)));
    if window().height.0 < 700. || ledger.cities.len() > 1 || ledger.sources.len() > 5 {
        list = list.child(view().flex_row().justify_center().child(back(ctrl)));
    }
    list
}

fn site_kind(kind: ResourceKind) -> BuildingKind {
    match kind {
        ResourceKind::Food => BuildingKind::Farm,
        ResourceKind::Timber => BuildingKind::Woodcutter,
        ResourceKind::Metal => BuildingKind::Mine,
        ResourceKind::Wealth => BuildingKind::Market,
        ResourceKind::Knowledge => BuildingKind::Library,
        ResourceKind::Oil => BuildingKind::OilWell,
    }
}

fn guidance(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Food => "Assign one citizen per Farm. Fishing Boats work known shoals.",
        ResourceKind::Timber => "Each nearby forest adds a job to a Timber camp.",
        ResourceKind::Metal => {
            "Mines run automatically. Build on highlighted hills to save Timber."
        }
        ResourceKind::Wealth => {
            "Connect two cities with a Caravan or two Harbors with a Trade Ship. Merchants work rare goods."
        }
        ResourceKind::Knowledge => {
            "Build Libraries to supply Knowledge and run more research projects together."
        }
        ResourceKind::Oil => {
            "Explore for dark Oil fields. Each well needs its own field inside your borders."
        }
    }
}

fn city_heading(ctrl: Controller, city: &CityAccount, resource: ResourceKind) -> View {
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(locate(ctrl, city.id, city.icon, &city.name, 40.));
    if let Some(growth) = city.growth {
        let id = city.id;
        row = row.child(hud_button(
            text(super::cities::milestone(&growth)),
            false,
            move || super::cities::open(ctrl, id),
        ));
    }
    match city.train {
        Err(reason) => row = row.child(small(cards::training_problem(reason))),
        Ok(offer) => {
            let label = if city.queue > 0 {
                format!("+ Citizen  ·  {} queued", city.queue)
            } else {
                format!("+ Citizen  ·  {} Food", offer.cost.food)
            };
            row = row.child(action(ctrl, label, Directive::citizen(city.id)));
        }
    }
    if window().width.0 > 695. {
        row = row.child(view().flex_1());
    }
    if city.train != Err(rise_core::sim::TrainingBlock::Producer) {
        row = row.child(build(ctrl, city.id, site_kind(resource)));
    }
    row
}

fn locate(ctrl: Controller, id: EntityId, icon: Sprite, name: &str, side: f32) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BG_SECONDARY)))
        .on_press(move || order(ctrl, Directive::Locate(id)))
        .child(sprite(icon, side))
        .child(
            text(format!("{name}  ›"))
                .text_color(rgb(TEXT_GOLD))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
}

fn build(ctrl: Controller, city: EntityId, kind: BuildingKind) -> View {
    let mut row = view().flex_row().items_center().gap_1().flex_wrap();
    let name = if kind == BuildingKind::Woodcutter {
        "Timber camp"
    } else {
        kind.spec().label
    };
    ctrl.hud.with(|h| {
        if !kind.unlocked(h.age, h.tech) {
            return row.child(small(format!("{name}  ·  {}", building_requirement(kind))));
        }
        let cost = h.catalog.price(BuildChoice::Building(kind));
        row = row.child(action(
            ctrl,
            format!("Build {name}"),
            Directive::Build { city, kind },
        ));
        row.child(small(cards::price_label(cost)))
    })
}

fn improvement(ctrl: Controller, city: &CityAccount) -> View {
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .items_center()
        .border_t_1()
        .border_color(rgb(EDGE))
        .pt_2();
    let Some(effect) = city.district else {
        return row;
    };
    let bonus = effect.output.enhanced - effect.output.baseline;
    let kind = effect.improvement.building;
    let label = kind.spec().label;
    if effect.active {
        row = row.child(
            text(format!(
                "{label}  ·  +{bonus} {} included",
                effect.output.kind.label()
            ))
            .text_sm()
            .text_color(rgb(JADE)),
        );
    } else if let Some(kind) = city.extension {
        row = row.child(build(ctrl, city.id, kind)).child(small(format!(
            "+{}%  ·  +{bonus} with current producers",
            effect.improvement.bonus_percent
        )));
    } else {
        row = row.child(small(format!("{label}  ·  Reserved or city contested")));
    }
    row
}

fn contribution(rate: SupplyRate, total: i32) -> View {
    let mut cell = view()
        .flex_row()
        .items_center()
        .gap_2()
        .flex_1()
        .min_w(px(90.));
    let Some(amount) = rate.regular().filter(|_| total > 0) else {
        return cell;
    };
    let share = (100 * amount + total / 2) / total;
    let width = ((window().width.0 - 576.) * 0.77).clamp(46., 215.);
    cell = cell
        .child(
            view().w(px(width)).h(px(5.)).bg(rgb(BG_SECONDARY)).child(
                view()
                    .h(px(5.))
                    .w(px(width * amount as f32 / total as f32))
                    .bg(rgb(JADE)),
            ),
        )
        .child(small(format!("{share}%")));
    cell
}

fn producer(ctrl: Controller, contributor: &Contributor, total: i32) -> View {
    let source = contributor.source;
    let status = match source.rate {
        SupplyRate::Gathering => "Gathering".to_owned(),
        SupplyRate::Starting => "On the way".to_owned(),
        SupplyRate::Regular(rate) => format!("+{rate}"),
    };
    let wide = window().width.0 > 599.;
    let mut title = locate(ctrl, source.id, contributor.icon, &contributor.label, 30.);
    let mut output = view().child(text(status).text_sm().text_color(rgb(JADE)));
    if wide {
        title = title.min_w(px(151.));
        output = output.min_w(px(58.));
    }
    let mut row = view()
        .flex_row()
        .gap_2()
        .flex_wrap()
        .items_center()
        .child(title)
        .child(output);
    if wide {
        row = row.child(contribution(source.rate, total));
    }
    if let Some(slots) = contributor.slots {
        let mut jobs = view().flex_row().gap_2().items_center();
        if slots.assigned > 0 {
            jobs = jobs.child(action(ctrl, "−", Directive::Release(source.id)));
        }
        jobs = jobs.child(small(format!(
            "{} / {} assigned",
            slots.assigned, slots.capacity
        )));
        if slots.available() > 0 {
            jobs = jobs.child(action(ctrl, "+", Directive::Assign(source.id)));
        }
        row = row.child(jobs);
    }
    row
}
