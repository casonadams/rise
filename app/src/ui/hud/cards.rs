use nsh_core::prelude::*;
use rise_core::sim::{Offer, TrainingBlock};
use rise_core::{
    Age, BuildingKind, ResearchOrder, ResearchProject, ResourceKind, Resources, TICKS_PER_SECOND,
    TechTrack, UnitKind, WonderKind,
};
use rise_render::art::Sprite;

use super::{age_button_label, research_status};
use crate::game::{Action, Controller, TacticalAction};
use crate::match_state::{BuildChoice, HudState};
use crate::ui::style::{BG_PANEL, BG_SECONDARY, EDGE, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, sprite};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Card {
    label: String,
    icon: Sprite,
    help: String,
    cost: Resources,
    status: Option<String>,
    time: u32,
    upgrade: Option<u8>,
}

impl Card {
    fn new(label: impl Into<String>, icon: Sprite, help: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            icon,
            help: help.into(),
            cost: Resources::default(),
            status: None,
            time: 0,
            upgrade: None,
        }
    }
    fn offer(mut self, offer: Offer) -> Self {
        self.cost = offer.cost;
        self.time = offer.ticks.div_ceil(TICKS_PER_SECOND);
        self
    }
    fn hint(&self) -> String {
        let time = if self.time == 0 {
            String::new()
        } else {
            format!("  ·  {}s", self.time)
        };
        let price = price_label(self.cost);
        let cost = if price.is_empty() {
            String::new()
        } else {
            format!("  ·  {price}")
        };
        let next = self.upgrade.map_or_else(String::new, |n| format!(" → {n}"));
        format!("{}{next}  ·  {}{cost}{time}", self.label, self.help)
    }
}

pub(in crate::ui) fn price_label(cost: Resources) -> String {
    charges(cost)
        .into_iter()
        .map(|(kind, amount)| format!("{} {}", amount, kind.label()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn card(
    ctrl: Controller,
    describe: impl Fn(&HudState) -> Card + 'static,
    action: impl Fn() -> Action + 'static + Copy,
) -> impl IntoElement {
    let suggested = computed(move || super::coach::highlights(ctrl, &action()));
    let data = computed(move || ctrl.hud.with(&describe));
    dynamic(move || {
        let card = data.get();
        let hint = card.hint();
        let charges = charges(card.cost);
        let width = if charges.len() > 3 { 182. } else { 124. };
        let content = card_content(ctrl, card, &charges);
        view()
            .flex_row()
            .items_center()
            .min_w(px(width))
            .max_w(px(196.))
            .flex_1()
            .h(px(51.))
            .px_1()
            .gap_1()
            .bg(move || rgb(if suggested.get() { 0x254743 } else { BG_PANEL }))
            .border_1()
            .border_color(move || rgb(if suggested.get() { TEXT_GOLD } else { EDGE }))
            .rounded_sm()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(BG_SECONDARY)).border_color(rgb(TEXT_GOLD)))
            .active(|s| s.opacity(0.78))
            .on_mouse_enter(move |_: &MouseEvent| ctrl.hint.set(Some(hint.clone())))
            .on_mouse_leave(move |_: &MouseEvent| ctrl.hint.set(None))
            .on_press(move || {
                ctrl.hint.set(None);
                ctrl.dispatch(action());
            })
            .child(content)
    })
}

pub(super) fn charges(cost: Resources) -> Vec<(ResourceKind, i32)> {
    ResourceKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let amount = cost.amount(kind);
            (amount > 0).then_some((kind, amount))
        })
        .collect()
}

fn card_content(ctrl: Controller, card: Card, charges: &[(ResourceKind, i32)]) -> View {
    let compact = card.label.len() >= 12 || (card.upgrade.is_some() && card.label.len() > 9);
    let mut label = view().flex_row().gap_1().items_center().child(
        text(card.label)
            .text_size(px(if compact { 11. } else { 12. }))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(TEXT_MAIN)),
    );
    if let Some(level) = card.upgrade {
        label = label.child(
            text(format!("→{level}"))
                .text_size(px(11.))
                .text_color(rgb(TEXT_GOLD)),
        );
    }
    if charges.len() == 3 && card.status.is_none() {
        return view()
            .flex_1()
            .gap_1()
            .items_center()
            .child(
                view()
                    .flex_row()
                    .gap_1()
                    .items_center()
                    .child(sprite(card.icon, 25.))
                    .child(label),
            )
            .child(price(ctrl, charges));
    }
    let detail = match card.status {
        Some(status) => text(status)
            .text_size(px(11.))
            .text_color(rgb(TEXT_MUTED))
            .into_element(),
        None => {
            let mut list = view();
            for part in charges.chunks(3) {
                list = list.child(price(ctrl, part));
            }
            list.into_element()
        }
    };
    let mut lines = view().flex_1();
    if charges.len() <= 3 {
        lines = lines.gap_1();
    }
    view()
        .flex_row()
        .flex_1()
        .gap_1()
        .items_center()
        .child(sprite(
            card.icon,
            if card.upgrade.is_some() { 29. } else { 38. },
        ))
        .child(lines.child(label).child(detail))
}

pub(super) fn price(ctrl: Controller, charges: &[(ResourceKind, i32)]) -> View {
    let mut row = view().flex_row().gap_1().items_center();
    for &(kind, amount) in charges {
        row = row.child(
            view()
                .flex_row()
                .items_center()
                .child(sprite(Sprite::resource(kind), 14.))
                .child(
                    text(amount.to_string())
                        .text_size(px(11.))
                        .text_color(move || {
                            ctrl.hud.with(|h| {
                                rgb(if h.resources.amount(kind) >= amount {
                                    TEXT_GOLD
                                } else {
                                    0xff9b82
                                })
                            })
                        }),
                ),
        );
    }
    row
}

pub(super) fn building(ctrl: Controller, kind: BuildingKind) -> impl IntoElement {
    project(ctrl, kind, move || {
        Action::StartBuild(BuildChoice::Building(kind))
    })
}

pub(super) fn project(
    ctrl: Controller,
    kind: BuildingKind,
    action: impl Fn() -> Action + 'static + Copy,
) -> impl IntoElement {
    let choice = BuildChoice::Building(kind);
    card(
        ctrl,
        move |h| {
            let cost = h.catalog.price(choice);
            let mut c = Card::new(
                if kind == BuildingKind::Woodcutter {
                    "Timber camp"
                } else {
                    kind.spec().label
                },
                h.architecture().building(kind),
                building_help(kind, h.age),
            )
            .offer(Offer {
                cost,
                ticks: kind
                    .crew_ticks(h.selection.available_builders.max(1))
                    .unwrap_or_default(),
            });
            if let Some(req) = kind.requirement().filter(|req| !req.met(h.age, h.tech)) {
                c.status = Some(if h.age < req.age {
                    req.age.label().trim_end_matches(" Age").to_owned()
                } else {
                    format!("{} {}", req.track.label(), req.level)
                });
            } else if kind == BuildingKind::City && h.cities.0 >= h.cities.1 {
                c.status = Some("Need Civic".into());
            }
            c
        },
        action,
    )
}

fn building_help(kind: BuildingKind, age: Age) -> String {
    match kind {
        BuildingKind::Farm => "Food from one citizen. Select a citizen to staff it as you build.",
        BuildingKind::Woodcutter => "Timber from citizens. Each nearby forest tile adds one job.",
        BuildingKind::Mine => {
            "Hills save Timber. Mines supply Metal automatically up to your Commerce Cap."
        }
        BuildingKind::OilWell => "Extracts Oil automatically on an untapped field.",
        BuildingKind::Market => "One per city. Train merchants, send caravans and exchange goods.",
        BuildingKind::Library => "Research technologies or advance to the next age.",
        BuildingKind::City => "Expand into neutral land at least six tiles from other cities.",
        BuildingKind::Granary | BuildingKind::LumberMill | BuildingKind::Smelter => {
            "Boosts production at linked workplaces in one secure city."
        }
        BuildingKind::Barracks | BuildingKind::Stable | BuildingKind::SiegeFactory => {
            let roster = UnitKind::ALL
                .into_iter()
                .filter(|&unit| kind.can_train(unit))
                .map(|unit| unit.spec_in(age).label)
                .collect::<Vec<_>>();
            return format!("Train {}.", roster.join(", "));
        }
        BuildingKind::Watchtower => "Defend local territory and research Allegiance.",
        BuildingKind::Fort => "Extend and defend your frontier.",
        BuildingKind::Airfield => {
            "One per city. Spend Oil to survey, deliver supplies or airlift up to eight troops."
        }
        BuildingKind::Harbor => "Fish shoals, connect ports and patrol the coast.",
        BuildingKind::Wonder => "Build a unique monument to earn wonder points.",
    }
    .into()
}

pub(super) fn wonder_benefits(entry: &crate::match_state::wonders::Entry) -> String {
    let spec = entry.kind.spec();
    let mut bonuses = format!(
        "{} wonder points  ·  +{} population  ·  {}-tile radius  ·  +{} Wealth per {}s",
        spec.points,
        entry.benefits.population,
        entry.benefits.claim_radius,
        entry.benefits.wealth,
        rise_core::sim::INCOME_SECONDS
    );
    if spec.attack_pct_bonus > 0 {
        bonuses.push_str(&format!("  ·  +{}% attack", spec.attack_pct_bonus));
    }
    if let Some(deal) = spec.patronage {
        bonuses.push_str(&format!(
            "  ·  +{} {} per city with a {}",
            deal.bonus,
            deal.resource.label(),
            deal.building.spec().label
        ));
    }
    bonuses
}

pub(super) fn wonder(ctrl: Controller, kind: WonderKind) -> impl IntoElement {
    let spec = kind.spec();
    card(
        ctrl,
        move |h| {
            let help = h
                .catalog
                .wonders
                .entry(kind)
                .map(wonder_benefits)
                .unwrap_or_default();
            let mut c = Card::new(spec.label, Sprite::wonder(kind), help);
            c.cost = spec.cost;
            let gallery = &h.catalog.wonders;
            c.status = gallery.card_status(kind);
            if let Some(support) = gallery.forecast(kind) {
                c.time = support.seconds;
                c.help.push_str(&format!(
                    "  ·  {}",
                    super::counted(
                        support.sponsors as usize,
                        "sponsoring city",
                        "sponsoring cities"
                    )
                ));
            }
            c
        },
        move || Action::StartBuild(BuildChoice::Wonder(kind)),
    )
}

pub(super) fn training_problem(block: TrainingBlock) -> &'static str {
    match block {
        TrainingBlock::Producer => "Unavailable",
        TrainingBlock::QueueFull => "Queue full",
        TrainingBlock::FishingGround => "Find shoals",
        TrainingBlock::TradeRoute => "No free route",
        TrainingBlock::Population => "At capacity",
    }
}

fn recruit_card(kind: UnitKind, age: Age, offer: Result<Offer, TrainingBlock>) -> Card {
    let spec = kind.spec_in(age);
    let card = Card::new(
        format!("+ {}", spec.label),
        Sprite::unit(kind, age),
        format!("{} health  ·  {} population", spec.max_hp, spec.pop_cost),
    );
    match offer {
        Ok(offer) => card.offer(offer),
        Err(block) => Card {
            status: Some(training_problem(block).into()),
            ..card
        },
    }
}

pub(super) fn train(ctrl: Controller, kind: UnitKind) -> impl IntoElement {
    card(
        ctrl,
        move |h| recruit_card(kind, h.age, h.catalog.unit(kind)),
        move || Action::QueueTrain(kind),
    )
}

pub(super) fn first_citizen(ctrl: Controller, city: rise_core::EntityId) -> impl IntoElement {
    use crate::{game::Control, match_state::ledger::Directive};
    card(
        ctrl,
        move |h| {
            let offer = h
                .catalog
                .opening_city
                .filter(|(id, _)| *id == city)
                .map_or(Err(TrainingBlock::Producer), |(_, offer)| offer);
            recruit_card(UnitKind::Citizen, h.age, offer)
        },
        move || Action::Session(Control::Economy(Directive::citizen(city))),
    )
}

fn tech_help(track: TechTrack) -> &'static str {
    match track {
        TechTrack::Military => "Stronger attacks, more population and advanced military buildings.",
        TechTrack::Civic => "Found another city and expand national borders.",
        TechTrack::Commerce => "Raise income limits and improve trade.",
        TechTrack::Science => "Cheaper, faster research and access to economic improvements.",
    }
}

pub(super) fn tech(ctrl: Controller, track: TechTrack) -> impl IntoElement {
    let project = ResearchProject::Technology(track);
    card(
        ctrl,
        move |h| {
            let label = format!("{} {}", track.label(), h.tech.level(track));
            let mut c = Card::new(label, Sprite::research(track), tech_help(track));
            if let Some(offer) = h.catalog.project(project) {
                c = c.offer(offer);
                c.status = research_status(h, project);
                c.upgrade = Some(h.tech.level(track) + 1);
            } else {
                c.status = Some("Maximum".into());
            }
            c
        },
        move || Action::Research(ResearchOrder::Library(track)),
    )
}

pub(super) fn advance(ctrl: Controller) -> impl IntoElement {
    card(
        ctrl,
        move |h| {
            let icon = Sprite::capital(h.selection.nation, h.age.next().unwrap_or(h.age));
            let mut c = Card::new(
                age_button_label(h),
                icon,
                "Advance your nation and improve combat strength.",
            );
            if let Some(next) = h.age.next() {
                let project = ResearchProject::AdvanceTo(next);
                if let Some(offer) = h.catalog.project(project) {
                    c = c.offer(offer);
                }
                if next == Age::Classical && h.tech.classical_techs_missing() != 0 {
                    c.status = Some(format!("Need {} tech", h.tech.classical_techs_missing()));
                } else {
                    c.status = research_status(h, project);
                }
            }
            c
        },
        || Action::AdvanceAge,
    )
}

pub(super) fn cancel(ctrl: Controller, project: ResearchProject) -> impl IntoElement {
    let name = match project {
        ResearchProject::Technology(track) => track.label(),
        ResearchProject::AdvanceTo(age) => age.label(),
        ResearchProject::Allegiance => "Allegiance",
    };
    super::hud_button(text(format!("Cancel {name}")), false, move || {
        ctrl.dispatch(Action::Tactical(TacticalAction::CancelResearch(project)))
    })
}

pub(super) fn flight(ctrl: Controller, service: rise_core::sim::AirService) -> impl IntoElement {
    use rise_core::sim::FlightBlock;
    card(
        ctrl,
        move |h| {
            let mut c = Card::new(
                service.label(),
                Sprite::service(service),
                crate::match_state::aviation::details(service),
            );
            c.cost = service.price();
            if let Some(board) = &h.selection.flights
                && let Err(reason) = board.offer(service)
            {
                c.status = Some(match reason {
                    FlightBlock::Busy if board.ready_in == 0 => "Scheduled".into(),
                    FlightBlock::Busy => format!("In {}s", board.ready_in),
                    FlightBlock::NoReserves => "No troops".into(),
                    FlightBlock::Disconnected => "City lost".into(),
                    FlightBlock::Unavailable
                    | FlightBlock::OutsideMap
                    | FlightBlock::OutOfRange
                    | FlightBlock::InsufficientResources
                    | FlightBlock::Unseen
                    | FlightBlock::NeedLand
                    | FlightBlock::NoLandingSite => "Unavailable".into(),
                });
            }
            c
        },
        move || Action::Tactical(TacticalAction::Dispatch(service)),
    )
}
