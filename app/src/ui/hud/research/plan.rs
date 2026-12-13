use super::{Age, BuildingKind, HudState, Milestone, ResearchProject, Sprite, TechTrack};
use rise_core::{
    MAX_TECH_LEVEL, UnitKind, WonderKind,
    sim::{Council, Seat, Victory},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Complete,
    Following,
    Ready,
    Queued,
    Active,
}

impl Milestone {
    pub(super) fn suggested(h: &HudState) -> Self {
        if let Some(goal) = super::super::coach::opening_study(h) {
            return Self::Technology(goal.track, 1);
        }
        if let Some(goal) = h
            .research
            .iter()
            .find_map(|(project, _)| Self::step(h, *project))
        {
            return goal;
        }
        if let Some(age) = h.age.next() {
            return Self::Era(age);
        }
        TechTrack::ALL
            .into_iter()
            .find_map(|track| Self::step(h, ResearchProject::Technology(track)))
            .unwrap_or(Self::Era(h.age))
    }

    pub(super) fn step(h: &HudState, project: ResearchProject) -> Option<Self> {
        match project {
            ResearchProject::AdvanceTo(age) => Some(Self::Era(age)),
            ResearchProject::Technology(track) => {
                let level = h.tech.level(track);
                (level < MAX_TECH_LEVEL).then(|| Self::Technology(track, level + 1))
            }
            ResearchProject::Allegiance => None,
        }
    }

    pub(super) fn next_project(self, h: &HudState) -> Option<ResearchProject> {
        match self {
            Self::Era(age) => h
                .age
                .next()
                .filter(|&next| next <= age)
                .map(ResearchProject::AdvanceTo),
            Self::Technology(track, level) => {
                (h.tech.level(track) < level).then_some(ResearchProject::Technology(track))
            }
        }
    }

    pub(super) fn stage(self, h: &HudState) -> Stage {
        let Some(project) = self.next_project(h) else {
            return Stage::Complete;
        };
        if Self::step(h, project) != Some(self) {
            return Stage::Following;
        }
        if let Some((_, time)) = h.research.iter().find(|(p, _)| *p == project) {
            return if time.is_some() {
                Stage::Active
            } else {
                Stage::Queued
            };
        }
        if (self == Self::Era(Age::Classical) && h.tech.classical_techs_missing() > 0)
            || !h.catalog.has(BuildingKind::Library)
        {
            return Stage::Following;
        }
        Stage::Ready
    }

    pub(in crate::ui::hud) fn icon(self) -> Sprite {
        match self {
            Self::Era(age) => Sprite::age(age),
            Self::Technology(track, _) => Sprite::research(track),
        }
    }

    pub(in crate::ui::hud) fn label(self) -> String {
        match self {
            Self::Era(age) => age.label().into(),
            Self::Technology(track, level) => format!("{} {level}", track.label()),
        }
    }

    pub(super) fn benefit(self, h: &HudState) -> String {
        match self {
            Self::Era(age) => era_effect(age, h.catalog.supports(BuildingKind::Harbor)),
            Self::Technology(track, level) => technology_effect(track, level, &h.council),
        }
    }

    pub(super) fn announcement(self, h: &HudState) -> String {
        let unlocked = self
            .unlocks(h)
            .into_iter()
            .filter(|u| u.requires(h).is_none())
            .map(Unlock::title)
            .collect::<Vec<_>>();
        if !unlocked.is_empty() {
            let extra = unlocked.len().saturating_sub(2);
            let mut names = unlocked[..unlocked.len().min(2)].join(" · ");
            if extra > 0 {
                names.push_str(&format!(" +{extra}"));
            }
            return format!("Unlocked  {names}");
        }
        match self {
            Self::Era(age) => format!("Units gain a {}% age bonus", age.combat_percent() - 100),
            Self::Technology(track, level) => {
                let Some(tech) = h.tech.projected(track, level) else {
                    return "Study complete".into();
                };
                match track {
                    TechTrack::Civic => {
                        format!("You can now govern {} cities", tech.city_limit(&h.council))
                    }
                    TechTrack::Commerce => {
                        format!("Commerce cap raised to {}", tech.commerce_limit(&h.council))
                    }
                    TechTrack::Military => format!(
                        "Population capacity +{} from Military",
                        tech.pop_cap_bonus()
                    ),
                    TechTrack::Science => {
                        format!("Research costs {}% less", tech.discount_percent())
                    }
                }
            }
        }
    }

    fn includes(self, age: Age, track: TechTrack, level: u8) -> bool {
        match self {
            Self::Era(a) => a == age,
            Self::Technology(t, n) => t == track && n == level,
        }
    }

    pub(super) fn unlocks(self, h: &HudState) -> Vec<Unlock> {
        let mut options = Vec::new();
        for kind in BuildingKind::ALL {
            let Some(req) = kind.requirement() else {
                continue;
            };
            if h.catalog.supports(kind) && self.includes(req.age, req.track, req.level) {
                options.push(Unlock {
                    feature: Feature::Building(
                        kind,
                        rise_render::art::Architecture::new(h.selection.nation, h.age.max(req.age)),
                    ),
                    other: self.companion(req.age, req.track, req.level),
                });
            }
        }
        for seat in Seat::ALL {
            let (age, level) = seat.requirements();
            if self.includes(age, TechTrack::Civic, level) {
                options.push(Unlock {
                    feature: Feature::Seat(seat),
                    other: self.companion(age, TechTrack::Civic, level),
                });
            }
        }
        self.landmarks(h, &mut options);
        options
    }

    fn companion(self, age: Age, track: TechTrack, level: u8) -> Option<Self> {
        match self {
            Self::Era(_) => Some(Self::Technology(track, level)),
            Self::Technology(_, _) => (age != Age::Ancient).then_some(Self::Era(age)),
        }
    }

    fn landmarks(self, h: &HudState, options: &mut Vec<Unlock>) {
        if let Self::Era(age) = self {
            for wonder in WonderKind::ALL {
                if wonder.spec().min_age == age {
                    options.push(Unlock {
                        feature: Feature::Wonder(wonder),
                        other: None,
                    });
                }
            }
        }
        if h.standings.offers_goal(Victory::Science)
            && self.includes(Age::Information, TechTrack::Science, MAX_TECH_LEVEL)
        {
            options.push(Unlock {
                feature: if h.standings.free_play.is_some() {
                    Feature::ScienceMilestone
                } else {
                    Feature::ScienceVictory
                },
                other: self.companion(Age::Information, TechTrack::Science, MAX_TECH_LEVEL),
            });
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Unlock {
    feature: Feature,
    pub other: Option<Milestone>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Feature {
    Building(BuildingKind, rise_render::art::Architecture),
    Seat(Seat),
    Wonder(WonderKind),
    ScienceVictory,
    ScienceMilestone,
}

impl Unlock {
    pub(in crate::ui::hud) fn icon(self) -> Sprite {
        match self.feature {
            Feature::Building(kind, design) => design.building(kind),
            Feature::Seat(seat) => Sprite::seal(seat.options()[0]),
            Feature::Wonder(wonder) => Sprite::wonder(wonder),
            Feature::ScienceVictory | Feature::ScienceMilestone => Sprite::GLOBE,
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self.feature {
            Feature::Building(kind, _) => kind.spec().label,
            Feature::Seat(seat) => seat.title(),
            Feature::Wonder(wonder) => wonder.spec().label,
            Feature::ScienceVictory => "Science victory",
            Feature::ScienceMilestone => "Science milestone",
        }
    }

    fn requires(self, h: &HudState) -> Option<Milestone> {
        self.other.filter(|goal| goal.stage(h) != Stage::Complete)
    }

    pub(super) fn hint(self, goal: Milestone, h: &HudState) -> String {
        if let Some(extra) = self.requires(h) {
            return format!("+ {}", extra.label());
        }
        if self.feature == Feature::ScienceMilestone {
            return format!("{} Libraries", rise_core::sim::SCIENCE_LIBRARIES);
        }
        if self.feature == Feature::ScienceVictory {
            return format!(
                "{} Libraries · {}s",
                rise_core::sim::SCIENCE_LIBRARIES,
                rise_core::sim::VICTORY_HOLD_SECONDS
            );
        }
        if goal.stage(h) == Stage::Complete {
            "Researched".into()
        } else {
            "On completion".into()
        }
    }
}

fn technology_effect(track: TechTrack, level: u8, council: &Council) -> String {
    let Some(tech) = rise_core::TechLevels::default().projected(track, level) else {
        return "Level unavailable".into();
    };
    match track {
        TechTrack::Military => format!(
            "+{}% attack strength and +{} population capacity.",
            tech.attack_percent() - 100,
            tech.pop_cap_bonus()
        ),
        TechTrack::Civic => format!(
            "Up to {} cities. Extend border influence by {} tiles.",
            tech.city_limit(council),
            tech.border_bonus()
        ),
        TechTrack::Commerce => format!(
            "+{}% production. Earn up to {} per capped resource every {}s.",
            tech.economy_percent() - 100,
            tech.commerce_limit(council),
            rise_core::sim::INCOME_SECONDS
        ),
        TechTrack::Science => format!(
            "{}% lower research costs, +{}% research speed and +{} sight.",
            tech.discount_percent(),
            tech.research_rate() - 100,
            tech.vision_bonus()
        ),
    }
}

fn era_effect(age: Age, waterways: bool) -> String {
    let Some(previous) = Age::ALL.into_iter().find(|a| a.next() == Some(age)) else {
        return "Found cities, staff farms and research two technologies at the Library.".into();
    };
    let upgrades = UnitKind::ALL
        .into_iter()
        .filter(|unit| waterways || !unit.is_vessel())
        .filter(|unit| unit.spec_in(previous) != unit.spec_in(age))
        .map(|unit| unit.era_label(age))
        .collect::<Vec<_>>();
    let mut effect = format!(
        "Age bonus +{}% to unit attacks.",
        age.combat_percent() - 100
    );
    if !upgrades.is_empty() {
        effect.push_str(&format!(" New units include {}.", upgrades.join(", ")));
    }
    effect
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::MatchState;
    use rise_core::{Command, Nation};

    #[test]
    fn discovery_news_respects_the_other_half_of_a_requirement() {
        let mut state =
            MatchState::skirmish(8, "Player", crate::skirmish::SoloSetup::new(Nation::Rome));
        let track = TechTrack::Science;
        state.pending_commands.push(Command::research(track));
        state.plan_solo();
        let goal = Milestone::Technology(track, 1);
        for _ in 0..60 * rise_core::TICKS_PER_SECOND {
            state.tick_solo();
            if state.world.factions[&state.local_faction].tech.level(track) == 1 {
                break;
            }
        }
        let mut h = state.hud();
        assert_eq!(h.bulletins.iter().find_map(|b| b.discovery()), Some(goal));
        assert!(goal.announcement(&h).contains("8% less"));
        let granary = goal
            .unlocks(&h)
            .into_iter()
            .find(|u| u.title() == "Granary")
            .unwrap();
        assert_eq!(granary.requires(&h), Some(Milestone::Era(Age::Classical)));
        h.age = Age::Classical;
        assert!(goal.announcement(&h).contains("Granary"));
        assert!(!goal.announcement(&h).contains("Airfield"));
        assert_eq!(granary.requires(&h), None);
    }

    #[test]
    fn library_and_adviser_follow_the_tutorial_and_avoid_duplicate_orders() {
        let mut state =
            MatchState::skirmish(7, "Player", crate::skirmish::SoloSetup::new(Nation::Rome));
        for track in [TechTrack::Science, TechTrack::Civic] {
            let hud = state.hud();
            assert_eq!(Milestone::suggested(&hud), Milestone::Technology(track, 1));
            let step = super::super::super::adviser::Step::suggest(&hud, None);
            assert_eq!(step.title, format!("Research {}", track.label()));
            assert_eq!(step.study(), Some(Milestone::Technology(track, 1)));
            state.pending_commands.push(Command::research(track));
            state.plan_solo();
        }
        let h = state.hud();
        for track in [TechTrack::Science, TechTrack::Civic] {
            assert_eq!(Milestone::Technology(track, 1).stage(&h), Stage::Queued);
        }
    }
}
