use super::{
    Advice, FIRST_WORKFORCE, HudState, OPENING_ARMY, QuickSelect, builder, defense, development,
    mission_advice,
};
use crate::match_state::{Affiliation, BuildChoice, Milestone};
use rise_core::{
    Age, BuildingKind, MAX_TECH_LEVEL, ResearchProject, ResourceKind, TechTrack,
    WONDER_VICTORY_POINTS,
    sim::{
        CONTROL_CITIES, SCIENCE_LIBRARIES, TERRITORY_THRESHOLD, Victory, VictoryRule, WonderBlock,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) enum Destination {
    Select(QuickSelect),
    Study(Milestone),
    Build(BuildingKind),
    Stock(ResourceKind),
    Wonders,
    Territory,
    Goals,
    Queues,
    Alert,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) struct Step {
    pub(in crate::ui::hud) title: String,
    pub(in crate::ui::hud) detail: &'static str,
    pub(in crate::ui::hud) destination: Destination,
}

impl Step {
    fn new(destination: Destination, title: impl Into<String>, detail: &'static str) -> Self {
        Self {
            destination,
            title: title.into(),
            detail,
        }
    }

    pub(in crate::ui::hud) fn suggest(h: &HudState, focus: Option<Victory>) -> Self {
        if let Some(mission) = mission_advice(h) {
            return mission.into();
        }
        if let Some(urgent) = priority(h) {
            return urgent;
        }
        if let Some(goal) = focus.filter(|&goal| h.standings.offers_goal(goal)) {
            if h.standings.reached(goal) {
                return Step::new(
                    Destination::Goals,
                    format!("{} milestone reached", goal.label()),
                    "Open Goals to choose a new milestone or review your progress.",
                );
            }
            return path(h, goal);
        }
        unpinned(h)
    }

    pub(in crate::ui::hud) fn study(&self) -> Option<Milestone> {
        if let Destination::Study(goal) = self.destination {
            Some(goal)
        } else {
            None
        }
    }
}

impl From<Advice> for Step {
    fn from((target, title, detail): Advice) -> Self {
        Self::new(Destination::Select(target), title, detail)
    }
}

fn unpinned(h: &HudState) -> Step {
    if !h.catalog.has(BuildingKind::Library) {
        return building(h, LIBRARY);
    }
    if let Some(goal) = super::super::coach::opening_study(h) {
        return Step::new(
            Destination::Study(Milestone::Technology(goal.track, 1)),
            goal.label,
            goal.detail,
        );
    }
    if h.selection.villagers < FIRST_WORKFORCE {
        return if h.catalog.incoming_citizens > 0 {
            recruiting_citizen()
        } else {
            Step::new(
                Destination::Select(QuickSelect::Building(BuildingKind::City)),
                "Train another citizen",
                "Select the capital and add a citizen. Right-click a resource deposit to gather.",
            )
        };
    }
    if h.cities.0 == 1 && h.cities.1 > 1 {
        return building(h, CITY);
    }
    if h.standings.free_play.is_some() {
        return free_play(h);
    }
    if h.selection.army < OPENING_ARMY {
        return conquest(h);
    }
    if h.cities.0 > 1 && h.catalog.has(BuildingKind::Market) {
        return path(h, automatic(h));
    }
    development(h).into()
}

fn free_play(h: &HudState) -> Step {
    if h.tech.civic == 0 {
        return technology(h, TechTrack::Civic);
    }
    if h.age == Age::Ancient {
        return advance(h, Age::Classical);
    }
    if h.tech.commerce == 0 {
        return technology(h, TechTrack::Commerce);
    }
    if !h.catalog.has(BuildingKind::Market) {
        return building(
            h,
            (
                BuildingKind::Market,
                "Choose a city district and train a Caravan to connect your towns.",
            ),
        );
    }
    if !h.catalog.has_unit(rise_core::UnitKind::Caravan) && h.standings.cities > 1 {
        return Step::new(
            Destination::Select(QuickSelect::Building(BuildingKind::Market)),
            "Connect your cities",
            "Train a Caravan at the Market. A round trip on connected land opens a trade road.",
        );
    }
    if let Some(goal) = rise_core::sim::FreePlayProgress::GOALS
        .iter()
        .rev()
        .copied()
        .find(|&goal| !h.standings.reached(goal))
    {
        return path(h, goal);
    }
    Step::new(
        Destination::Goals,
        "All milestones reached",
        "Keep building or open Goals to explore your history.",
    )
}

fn recruiting_citizen() -> Step {
    Step::new(
        Destination::Queues,
        "A builder is on the way",
        "Your city is training a Citizen. Check when the recruit will be ready.",
    )
}

fn priority(h: &HudState) -> Option<Step> {
    if let Some(alert) = h.standings.alert {
        return Some(Step::new(
            Destination::Alert,
            "Defend your territory",
            alert.message,
        ));
    }
    let (nation, goal) = h.standings.leader()?;
    if nation.affiliation == Affiliation::Player
        && goal == Victory::Science
        && h.standings.libraries == SCIENCE_LIBRARIES
        && h.resources.can_afford(
            h.catalog
                .price(BuildChoice::Building(BuildingKind::Library)),
        )
    {
        return Some(Step::new(
            Destination::Build(BuildingKind::Library),
            "Build a spare Library",
            "Choose a safe district so losing one Library won’t interrupt the countdown.",
        ));
    }
    let label = goal.label();
    let (title, detail) = match nation.affiliation {
        Affiliation::Player => (format!("Protect your {label} lead"), protect(goal)),
        Affiliation::Ally => (format!("Help {} hold {label}", nation.name), protect(goal)),
        Affiliation::Rival => (format!("Contest {} · {label}", nation.name), contest(goal)),
    };
    Some(Step::new(Destination::Territory, title, detail))
}

fn protect(goal: Victory) -> &'static str {
    match goal {
        Victory::Science => "Guard the capital and Libraries until the research countdown ends.",
        Victory::Wonders => "Defend the capital and completed wonders until the countdown ends.",
        Victory::Territory => "Keep border cities secure. Losing ground can reset the countdown.",
        Victory::Conquest | Victory::Prestige | Victory::Mission => {
            "Hold your capital and secure your borders."
        }
    }
}

fn contest(goal: Victory) -> &'static str {
    match goal {
        Victory::Science => {
            "Scout for Libraries. Reducing the count below the goal interrupts the countdown."
        }
        Victory::Wonders => {
            "Scout for completed wonders or challenge the rival capital to break the countdown."
        }
        Victory::Territory => {
            "Claim disputed ground or retake border cities to interrupt the countdown."
        }
        Victory::Conquest | Victory::Prestige | Victory::Mission => {
            "Recover lost land and defend your capital."
        }
    }
}

fn automatic(h: &HudState) -> Victory {
    match h.standings.rules {
        VictoryRule::Conquest => Victory::Conquest,
        VictoryRule::Dominion => Victory::Territory,
        VictoryRule::Prestige => Victory::Prestige,
        VictoryRule::Standard
            if h.catalog.wonders.ours().is_some()
                || h.wonder_points >= WONDER_VICTORY_POINTS / 2 =>
        {
            Victory::Wonders
        }
        VictoryRule::Standard if h.standings.territory >= TERRITORY_THRESHOLD / 2 => {
            Victory::Territory
        }
        VictoryRule::Standard
            if h.standings.libraries >= SCIENCE_LIBRARIES
                || h.tech.science >= MAX_TECH_LEVEL.div_ceil(2) =>
        {
            Victory::Science
        }
        VictoryRule::Standard => Victory::Conquest,
    }
}

fn path(h: &HudState, goal: Victory) -> Step {
    match goal {
        Victory::Conquest => conquest(h),
        Victory::Territory => territory(h),
        Victory::Prestige => prestige(h),
        Victory::Science => science(h),
        Victory::Wonders => wonders(h),
        Victory::Mission => unpinned(h),
    }
}

fn science(h: &HudState) -> Step {
    if !h.catalog.has(BuildingKind::Library) {
        return building(h, LIBRARY);
    }
    if let Some(opening) = super::super::coach::opening_study(h) {
        return technology(h, opening.track);
    }
    let libraries = h.standings.libraries;
    if libraries < SCIENCE_LIBRARIES && !h.research.is_empty() {
        return building(h, LIBRARY);
    }
    if h.tech.science < MAX_TECH_LEVEL
        && !queued(h, ResearchProject::Technology(TechTrack::Science))
    {
        return technology(h, TechTrack::Science);
    }
    if let Some(age) = h.age.next() {
        return advance(h, age);
    }
    if libraries < SCIENCE_LIBRARIES {
        return building(h, LIBRARY);
    }
    Step::new(
        Destination::Queues,
        "Finish research",
        "Check progress on the last Library project.",
    )
}

fn territory(h: &HudState) -> Step {
    if h.cities.0 < h.cities.1 && h.standings.cities < CONTROL_CITIES {
        return building(h, CITY);
    }
    if h.tech.civic < MAX_TECH_LEVEL
        && (h.cities.0 == h.cities.1 || !queued(h, ResearchProject::Technology(TechTrack::Civic)))
    {
        return technology(h, TechTrack::Civic);
    }
    if h.cities.0 < h.cities.1 {
        return building(h, CITY);
    }
    if h.standings.free_play.is_some() {
        return building(h, FORT);
    }
    if !h.catalog.has(BuildingKind::Fort) && BuildingKind::Fort.unlocked(h.age, h.tech) {
        return building(h, FORT);
    }
    Step::new(
        Destination::Territory,
        "Find a contested border",
        "Check for open land or rival cities that would connect your territory.",
    )
}

fn prestige(h: &HudState) -> Step {
    if h.cities.0 < h.cities.1 {
        return building(h, CITY);
    }
    if h.tech.civic < MAX_TECH_LEVEL {
        return technology(h, TechTrack::Civic);
    }
    if let Some(age) = h.age.next() {
        return advance(h, age);
    }
    if let Some(track) = TechTrack::ALL
        .into_iter()
        .find(|&track| h.tech.level(track) < MAX_TECH_LEVEL)
    {
        return technology(h, track);
    }
    wonders(h)
}

fn wonders(h: &HudState) -> Step {
    let catalog = &h.catalog.wonders;
    if let Some(bid) = catalog.ours() {
        return Step::new(
            Destination::Wonders,
            format!("Visit {}", bid.kind.spec().label),
            "Visit the host city and check when your wonder will finish.",
        );
    }
    let needs_project = h.standings.offers_goal(Victory::Wonders) && !catalog.completed_project;
    let project = catalog
        .entries
        .iter()
        .filter(|e| e.builder.is_none() && e.blocked != Some(WonderBlock::Taken))
        .filter(|e| !needs_project || e.kind.spec().patronage.is_some())
        .min_by_key(|e| (e.blocked.is_some(), e.kind.spec().min_age));
    if let Some(project) = project {
        if project.blocked == Some(WonderBlock::Age)
            && let Some(age) = h.age.next()
        {
            return advance(h, age);
        }
        return Step::new(
            Destination::Wonders,
            format!("Plan {}", project.kind.spec().label),
            if needs_project {
                "Compare sponsors and costs. The Wonders goal requires a completed city project."
            } else {
                "Compare costs and bonuses. Every completed wonder adds points."
            },
        );
    }
    Step::new(
        Destination::Territory,
        "Review wonder locations",
        "All suitable wonders are held. Review the map or choose another goal.",
    )
}

fn conquest(h: &HudState) -> Step {
    if h.selection.army < OPENING_ARMY {
        if h.selection.army + h.catalog.incoming_army >= OPENING_ARMY {
            return Step::new(
                Destination::Queues,
                "Reinforcements on the way",
                "Check the training queue and set a rally point.",
            );
        }
        if !h.catalog.has(BuildingKind::Barracks) {
            return building(h, BARRACKS);
        }
        if h.pop_used >= h.pop_cap && h.tech.military < MAX_TECH_LEVEL {
            return technology(h, TechTrack::Military);
        }
        return defense(h).into();
    }
    if h.tech.military == 0 {
        return technology(h, TechTrack::Military);
    }
    if let Some(scout) = h.catalog.explorer
        && !h.catalog.rival_capital_known
    {
        return Step::new(
            Destination::Select(QuickSelect::Entity(scout)),
            "Scout the frontier",
            "Select your scout and choose Explore to find a route to the rival capital.",
        );
    }
    Step::new(
        Destination::Select(QuickSelect::Army),
        "Advance on a rival city",
        "Shift+A advances while engaging opponents. Bring infantry to hold a breached city.",
    )
}

fn queued(h: &HudState, project: ResearchProject) -> bool {
    h.research.iter().any(|&(job, _)| job == project)
}

fn technology(h: &HudState, track: TechTrack) -> Step {
    let level = h.tech.level(track);
    if level >= MAX_TECH_LEVEL {
        return Step::new(
            Destination::Territory,
            "Secure your borders",
            "Check which cities and routes need support.",
        );
    }
    study(
        h,
        Milestone::Technology(track, level + 1),
        ResearchProject::Technology(track),
    )
}

fn advance(h: &HudState, next: Age) -> Step {
    if next == Age::Classical && h.tech.classical_techs_missing() > 0 {
        if let Some(study) = super::super::coach::opening_study(h) {
            return technology(h, study.track);
        }
        return Step::new(
            Destination::Queues,
            "Finish the opening studies",
            "The Classical Age requires two completed technologies.",
        );
    }
    study(h, Milestone::Era(next), ResearchProject::AdvanceTo(next))
}

fn study(h: &HudState, goal: Milestone, project: ResearchProject) -> Step {
    if !h.catalog.has(BuildingKind::Library) {
        return building(h, LIBRARY);
    }
    if queued(h, project) {
        return Step::new(
            Destination::Queues,
            format!("Finish {}", goal.label()),
            "This project is already on the schedule. Check the queue for progress.",
        );
    }
    Step::new(
        Destination::Study(goal),
        format!("Research {}", goal.label()),
        "Check the cost, time and benefits in the research tree.",
    )
}

const CITY: (BuildingKind, &str) = (
    BuildingKind::City,
    "Choose a clear site on the frontier. Look for the suggested plots.",
);
const LIBRARY: (BuildingKind, &str) = (
    BuildingKind::Library,
    "Add a Library to research more than one project at a time.",
);
const FORT: (BuildingKind, &str) = (
    BuildingKind::Fort,
    "Place a Fort where it can extend your border and secure a crossing.",
);
const BARRACKS: (BuildingKind, &str) = (
    BuildingKind::Barracks,
    "Build close to the frontier where you need reinforcements.",
);

fn building(h: &HudState, (kind, tip): (BuildingKind, &'static str)) -> Step {
    if let Some(requirement) = kind.requirement() {
        if h.age < requirement.age
            && let Some(next) = h.age.next()
        {
            return advance(h, next);
        }
        if h.tech.level(requirement.track) < requirement.level {
            return technology(h, requirement.track);
        }
    }
    let name = kind.spec().label;
    if h.catalog.construction.contains(&kind) {
        return Step::new(
            Destination::Queues,
            format!("{name} under construction"),
            "Visit the site in Queues to check progress or send more builders.",
        );
    }
    let cost = h.catalog.price(BuildChoice::Building(kind));
    if let Some(resource) = ResourceKind::ALL
        .into_iter()
        .find(|&r| h.resources.amount(r) < cost.amount(r))
    {
        let need = cost.amount(resource) - h.resources.amount(resource);
        return Step::new(
            Destination::Stock(resource),
            format!("{name} · {need} more {}", resource.label()),
            "Open the economy panel to check jobs, production and income limits.",
        );
    }
    if kind.requires_builder() && h.idle_citizens == 0 && h.selection.available_builders == 0 {
        if h.catalog.incoming_citizens > 0 {
            return recruiting_citizen();
        }
        if h.pop_used < h.pop_cap && h.catalog.has(BuildingKind::City) {
            return Step::new(
                Destination::Select(QuickSelect::Building(BuildingKind::City)),
                format!("Train a builder for a {name}"),
                "Add a Citizen in the city to keep your other workers on the job.",
            );
        }
        return Step::new(
            Destination::Select(builder(h)),
            format!("Choose a builder for a {name}"),
            "Select a worker to move them off their current job.",
        );
    }
    Step::new(Destination::Build(kind), format!("Place {name}"), tip)
}

#[cfg(test)]
mod tests;
