use super::{cards, hud_button, ledger};
use crate::{
    game::{Action, Control, Controller, Panel},
    match_state::ledger::{CityAccount, Directive},
    ui::style::{
        BG_PAGE, BG_SECONDARY, EDGE, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, caption, sprite,
    },
};
use nsh_core::prelude::*;
use rise_core::{
    Age, BuildingKind, EntityId, FIXED_SCALE,
    sim::{CITY_ECONOMIC_RADIUS, CityTier, Development},
};
use rise_render::art::{Borough, Sprite};

pub(super) fn open(ctrl: Controller, city: EntityId) {
    ctrl.dispatch(Action::Session(Control::Panel(Panel::Cities(city))));
}

pub(super) fn milestone(growth: &Development) -> String {
    let tier = growth.tier();
    match tier.next() {
        Some(next) => format!(
            "{}  {}/{}",
            tier.label(),
            growth.variety(),
            next.building_types()
        ),
        None => tier.label().to_owned(),
    }
}

pub(super) fn shortcut(ctrl: Controller) -> impl IntoElement {
    let current = computed(move || ctrl.hud.with(|h| h.selection.city));
    dynamic(move || {
        let Some((id, growth)) = current.get() else {
            return view();
        };
        view()
            .gap_1()
            .items_center()
            .child(
                text(milestone(&growth))
                    .text_xs()
                    .text_color(rgb(TEXT_GOLD)),
            )
            .child(hud_button(text("City plan  O"), false, move || {
                open(ctrl, id)
            }))
    })
}

pub(super) fn panel(ctrl: Controller, id: EntityId) -> impl IntoElement {
    let list = computed(move || ctrl.ledger.with(|l| l.cities.clone()));
    view()
        .gap_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(
                    text("City plan")
                        .font_family(SERIF)
                        .text_size(px(26.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(view().flex_1())
                .child(ledger::back(ctrl)),
        )
        .child(dynamic(move || {
            let cities = list.get();
            let mut content = view().gap_3();
            if cities.len() > 1 {
                content = content.child(navigation(ctrl, id, &cities));
            }
            if let Some(city) = cities.iter().find(|c| c.id == id)
                && let Some(growth) = city.growth
            {
                content.child(details(ctrl, city, &growth))
            } else {
                content.child(
                    text("You need control of this city to plan its growth.")
                        .text_color(rgb(TEXT_MAIN)),
                )
            }
        }))
}

fn navigation(ctrl: Controller, current: EntityId, cities: &[CityAccount]) -> View {
    let mut row = view().flex_row().flex_wrap().gap_1();
    for city in cities {
        let id = city.id;
        row = row.child(hud_button(
            text(city.name.clone()),
            current == id,
            move || open(ctrl, id),
        ));
    }
    row
}

fn details(ctrl: Controller, city: &CityAccount, growth: &Development) -> View {
    let id = city.id;
    let design = ctrl.hud.with(|h| h.architecture());
    let mut projects = view().flex_row().flex_wrap().gap_1();
    let mut local = view().flex_row().flex_wrap().gap_1();
    for kind in BuildingKind::ALL {
        if let Some(site) = growth.site(kind) {
            let icon = if id == site {
                city.icon
            } else {
                design.building(kind)
            };
            local = local.child(locate(ctrl, icon, kind, site));
        } else if kind != BuildingKind::City && ctrl.hud.with(|h| h.catalog.supports(kind)) {
            projects = projects.child(cards::project(ctrl, kind, move || {
                Action::Session(Control::Economy(Directive::Build { city: id, kind }))
            }));
        }
    }
    view().gap_2()
        .child(heading(ctrl,city,growth))
        .child(benchmarks(design.age,growth))
        .child(caption("LOCAL BUILDINGS  ·  SELECT TO VISIT"))
        .child(local)
        .child(caption("NEW PROJECTS  ·  SELECT TO PLACE"))
        .child(text(move|| {
            ctrl.hint.get().or_else(|| ctrl.notice.get()).unwrap_or_else(|| {
                let radius=CITY_ECONOMIC_RADIUS/FIXED_SCALE;
                format!("Each type counts once. Complete it within {radius} tiles of the nearest city. A Wonder also counts.")
            })
        }).text_sm().text_color(rgb(TEXT_MAIN)))
        .child(projects)
}

fn heading(ctrl: Controller, city: &CityAccount, growth: &Development) -> View {
    let id = city.id;
    let queue = city.queue;
    let mut actions =
        view()
            .flex_row()
            .flex_wrap()
            .gap_1()
            .child(hud_button(text("Visit"), false, move || {
                locate_order(ctrl, id)
            }));
    if let Ok(offer) = city.train {
        let label = if queue > 0 {
            format!("+ Citizen · {queue} queued")
        } else {
            format!("+ Citizen · {} Food", offer.cost.food)
        };
        actions = actions.child(hud_button(text(label), false, move || {
            ctrl.dispatch(Action::Session(Control::Economy(Directive::citizen(id))));
        }));
    }
    let size = if window().width.0 < 510. { 52. } else { 82. };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(sprite(city.icon, size))
        .child(
            view()
                .gap_1()
                .child(
                    text(city.name.clone())
                        .font_family(SERIF)
                        .text_size(px(24.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(text(milestone(growth)).text_color(rgb(TEXT_MAIN))),
        )
        .child(view().flex_1())
        .child(actions)
}

fn benchmarks(age: Age, growth: &Development) -> View {
    let mut row = view().flex_row().flex_wrap().gap_1();
    for (tier, art) in [
        (CityTier::City, Borough::Square),
        (CityTier::Metropolis, Borough::Landmark),
    ] {
        let active = growth.tier() == tier;
        let n = tier.building_types();
        let progress = match growth.tier().cmp(&tier) {
            std::cmp::Ordering::Less if n - growth.variety() == 1 => "1 more type".into(),
            std::cmp::Ordering::Less => format!("{} more types", n - growth.variety()),
            std::cmp::Ordering::Equal => "Current".into(),
            std::cmp::Ordering::Greater => "Reached".into(),
        };
        let label = format!("{}  ·  {progress}", tier.label());
        let benefits = format!(
            "+{} population  ·  +{} border",
            tier.population_bonus(),
            tier.border_bonus()
        );
        row = row.child(
            view()
                .flex_1()
                .min_w(px(222.))
                .bg(rgb(BG_PAGE))
                .border_1()
                .border_color(rgb(if active { TEXT_GOLD } else { EDGE }))
                .flex_row()
                .items_center()
                .gap_2()
                .p_2()
                .child(sprite(Sprite::borough(art, age), 50.))
                .child(
                    view()
                        .flex_1()
                        .gap_1()
                        .child(
                            text(label)
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(if active { TEXT_GOLD } else { TEXT_MAIN })),
                        )
                        .child(text(benefits).text_xs().text_color(rgb(TEXT_MUTED)))
                        .child(progress_bar(n, growth.variety())),
                ),
        );
    }
    row
}

fn progress_bar(length: usize, filled: usize) -> View {
    let mut row = view().flex_row().gap_1();
    for step in 0..length {
        row = row.child(view().flex_1().h(px(4.)).bg(rgb(if step < filled {
            0x7edfc2
        } else {
            EDGE
        })));
    }
    row
}

fn locate(ctrl: Controller, icon: Sprite, kind: BuildingKind, id: EntityId) -> View {
    view()
        .flex_row()
        .items_center()
        .p_1()
        .gap_1()
        .bg(rgb(BG_SECONDARY))
        .rounded_sm()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(EDGE)))
        .on_press(move || locate_order(ctrl, id))
        .child(sprite(icon, 31.))
        .child(
            text(format!("{}  › ", kind.spec().label))
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        )
}

fn locate_order(ctrl: Controller, id: EntityId) {
    ctrl.dispatch(Action::Session(Control::Economy(Directive::Locate(id))));
}
