mod display;

pub(super) use display::callout;

use super::{Deck, mission};
use crate::game::{Action, Control, Controller, Guidance, Panel, TacticalAction};
use crate::match_state::{BuildChoice, CommandMode, FieldOrder, HudState, QuickSelect};
use nsh_core::prelude::*;
use rise_core::sim::{Chapter, Objective, Opening};
use rise_core::{
    Age, BuildingKind, ResearchOrder, ResearchProject, ResourceKind, TechTrack, UnitKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lesson {
    Study(Study),
    Citizen,
    Scout,
    Researching,
    Settler,
    Recruiting,
    City,
    Settling,
    Classical,
    Advancing,
    Granary,
    Storing,
    Staff,
    Library,
}

fn next(h: &HudState) -> Option<Lesson> {
    if h.catalog.opening != Opening::Ancient
        || h.standings.defeated
        || h.standings.alert.is_some()
        || h.standings.leader().is_some()
        || h.winner.is_some()
        || !matches!(h.standings.chapter, None | Some(Chapter::Landfall))
        || h.age > Age::Classical
    {
        return None;
    }
    studies(h).or_else(|| expansion(h))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Study {
    pub(super) track: TechTrack,
    title: &'static str,
    pub(super) label: &'static str,
    pub(super) detail: &'static str,
}

pub(super) fn opening_study(h: &HudState) -> Option<Study> {
    const OPENING: [Study; 2] = [
        Study {
            track: TechTrack::Science,
            title: "Start with Science",
            label: "Research Science",
            detail: "Science reduces the cost and time of future research. Study it first at your Library.",
        },
        Study {
            track: TechTrack::Civic,
            title: "Expand your borders",
            label: "Research Civic",
            detail: "Civic unlocks a second city. Queue it now and the Library will study it next.",
        },
    ];
    OPENING.into_iter().find(|step| {
        h.tech.level(step.track) == 0
            && !h
                .research
                .iter()
                .any(|(p, _)| *p == ResearchProject::Technology(step.track))
    })
}

fn studies(h: &HudState) -> Option<Lesson> {
    if !h.catalog.has(BuildingKind::Library) {
        return Some(Lesson::Library);
    }
    opening_study(h).map(Lesson::Study)
}

fn expansion(h: &HudState) -> Option<Lesson> {
    let building = |kind| h.catalog.construction.contains(&kind);
    let needs_city = h.cities.0 < 2 && !building(BuildingKind::City);
    let needs_storage = !h.catalog.has(BuildingKind::Granary) && !building(BuildingKind::Granary);
    let builder_needed =
        needs_city || (needs_storage && h.age >= Age::Classical && !building(BuildingKind::City));
    if builder_needed && h.idle_citizens == 0 && h.catalog.incoming_citizens == 0 {
        return Some(Lesson::Citizen);
    }
    if h.tech.civic == 0 || h.tech.science == 0 && !needs_city {
        return Some(during_research(h));
    }
    if needs_city {
        return Some(if h.idle_citizens > 0 {
            Lesson::City
        } else {
            Lesson::Recruiting
        });
    }
    harvest(h)
}

fn during_research(h: &HudState) -> Lesson {
    if h.catalog.explorer.is_some() {
        return Lesson::Scout;
    }
    if h.cities.0 < 2 && h.tech.civic == 0 && h.idle_citizens > 0 {
        return Lesson::Settler;
    }
    Lesson::Researching
}

fn harvest(h: &HudState) -> Option<Lesson> {
    let building = |kind| h.catalog.construction.contains(&kind);
    if h.age == Age::Ancient {
        let advancing = h
            .research
            .iter()
            .any(|(p, _)| *p == ResearchProject::AdvanceTo(Age::Classical));
        return Some(if advancing {
            Lesson::Advancing
        } else {
            Lesson::Classical
        });
    }
    if building(BuildingKind::City) {
        return Some(Lesson::Settling);
    }
    if !h.catalog.has(BuildingKind::Granary) && !building(BuildingKind::Granary) {
        return Some(if h.idle_citizens > 0 {
            Lesson::Granary
        } else {
            Lesson::Recruiting
        });
    }
    if building(BuildingKind::Granary) {
        return Some(Lesson::Storing);
    }
    h.standings
        .objectives
        .iter()
        .any(|p| matches!(p.objective, Objective::Harvest(_)) && !p.complete())
        .then_some(Lesson::Staff)
}

impl Lesson {
    fn command(self) -> Option<Action> {
        let build = |kind| Action::StartBuild(BuildChoice::Building(kind));
        Some(match self {
            Self::Study(goal) => Action::Research(ResearchOrder::Library(goal.track)),
            Self::Citizen => Action::QueueTrain(UnitKind::Citizen),
            Self::Scout => Action::Tactical(TacticalAction::Direct(FieldOrder::Explore)),
            Self::Classical => Action::AdvanceAge,
            Self::City => build(BuildingKind::City),
            Self::Granary => build(BuildingKind::Granary),
            Self::Library => build(BuildingKind::Library),
            Self::Staff => Action::Session(Control::Panel(Panel::Economy(ResourceKind::Food))),
            Self::Researching
            | Self::Settler
            | Self::Recruiting
            | Self::Advancing
            | Self::Settling
            | Self::Storing => return None,
        })
    }

    fn select(self, h: &HudState) -> Option<QuickSelect> {
        let building =
            |kind| (h.selected_building != Some(kind)).then_some(QuickSelect::Building(kind));
        match self {
            Self::Study(_) | Self::Classical => building(BuildingKind::Library),
            Self::Citizen => building(BuildingKind::City),
            Self::Settler => (h.selection.idle_builders == 0).then_some(QuickSelect::IdleCitizen),
            Self::Scout => h
                .catalog
                .explorer
                .filter(|&id| h.selection.single_unit != Some(id))
                .map(QuickSelect::Entity),
            Self::Library | Self::City | Self::Granary
                if !h.can_build || (h.idle_citizens > 0 && h.selection.idle_builders == 0) =>
            {
                Some(super::adviser::builder(h))
            }
            Self::Library
            | Self::City
            | Self::Granary
            | Self::Staff
            | Self::Researching
            | Self::Recruiting
            | Self::Advancing
            | Self::Settling
            | Self::Storing => None,
        }
    }

    fn highlights(self, action: &Action) -> bool {
        use crate::match_state::ledger::{Directive, QueueEdit};
        match (self.command(), action) {
            (
                Some(Action::QueueTrain(a)),
                Action::Session(Control::Economy(Directive::Training(_, QueueEdit::Recruit(b)))),
            ) => a == *b,
            (Some(Action::Research(a)), Action::Research(b)) => a == *b,
            (Some(Action::AdvanceAge), Action::AdvanceAge) => true,
            (Some(Action::StartBuild(a)), Action::StartBuild(b)) => a == *b,
            (Some(Action::QueueTrain(a)), Action::QueueTrain(b)) => a == *b,
            _ => false,
        }
    }
}

fn lesson(ctrl: Controller) -> Option<Lesson> {
    if ctrl.objective.get().is_some()
        || ctrl.guidance.get() == Guidance::Off
        || ctrl.room_code.get().is_some()
    {
        return None;
    }
    ctrl.hud.with(next)
}

pub(super) fn highlights(ctrl: Controller, action: &Action) -> bool {
    lesson(ctrl).is_some_and(|lesson| lesson.highlights(action))
}

pub(super) fn scouting(ctrl: Controller) -> bool {
    lesson(ctrl) == Some(Lesson::Scout)
}

pub(super) fn tracker(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    let task = computed(move || lesson(ctrl));
    dynamic(move || match (ctrl.objective.get(), task.get()) {
        (Some(goal), _) => super::adviser::tracker(ctrl, deck, goal).into_element(),
        (None, None) => mission::tracker(ctrl, deck).into_element(),
        (None, Some(goal)) => display::prompt(ctrl, deck, goal).into_element(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{ClickKind, MatchState};
    use rise_core::{Command, TICKS_PER_SECOND};

    fn time(game: &mut MatchState, seconds: u32) {
        for _ in 0..seconds * TICKS_PER_SECOND {
            game.tick_solo();
        }
    }

    fn place_suggestion(game: &mut MatchState, kind: BuildingKind) {
        let guide = next(&game.hud()).unwrap();
        if let Some(target) = guide.select(&game.hud()) {
            game.quick_select(target);
        }
        let choice = BuildChoice::Building(kind);
        assert!(guide.highlights(&Action::StartBuild(choice)));
        assert!(guide.select(&game.hud()).is_none());
        game.start_build(choice);
        game.focus_site(kind);
        game.handle_click(
            game.camera.viewport_w * 0.5,
            game.camera.viewport_h * 0.5,
            ClickKind::Select,
        );
        game.plan_solo();
        assert!(game.hud().catalog.construction.contains(&kind));
    }

    #[test]
    fn a_countdown_takes_priority_over_the_opening_guide() {
        let game = MatchState::campaign(Chapter::Landfall, "Me");
        let mut h = game.hud();
        assert!(next(&h).is_some());
        h.standings.nations[0].bid = Some(rise_core::sim::VictoryBid {
            kind: rise_core::sim::Victory::Science,
            remaining: 30,
        });
        assert!(next(&h).is_none());
    }

    #[test]
    fn one_pending_recruit_is_enough_when_all_builders_are_busy() {
        let mut game = MatchState::campaign(Chapter::Landfall, "Me");
        game.quick_select(QuickSelect::IdleCitizen);
        game.pending_commands.extend([
            Command::Move {
                units: game.selected.clone(),
                target: rise_core::Vec2::from_tile(14, 14),
            },
            Command::research(TechTrack::Science),
            Command::research(TechTrack::Civic),
        ]);
        game.plan_solo();
        assert_eq!(game.hud().idle_citizens, 0);
        assert_eq!(next(&game.hud()), Some(Lesson::Citizen));
        game.quick_select(QuickSelect::Building(BuildingKind::City));
        game.queue_train(UnitKind::Citizen);
        game.plan_solo();
        assert_eq!(game.hud().catalog.incoming_citizens, 1);
        assert_eq!(next(&game.hud()), Some(Lesson::Scout));
    }

    #[test]
    fn landfall_can_be_won_by_following_the_highlighted_commands_and_sites() {
        let mut game = MatchState::campaign(Chapter::Landfall, "Me");
        let library = QuickSelect::Building(BuildingKind::Library);
        assert_eq!(
            next(&game.hud()).unwrap().select(&game.hud()),
            Some(library)
        );
        game.quick_select(library);
        for track in [TechTrack::Science, TechTrack::Civic] {
            let study = ResearchOrder::Library(track);
            assert!(
                next(&game.hud())
                    .unwrap()
                    .highlights(&Action::Research(study))
            );
            game.pending_commands.push(Command::Research(study));
            game.plan_solo();
        }
        assert_eq!(game.hud().idle_citizens, 1);
        assert_eq!(next(&game.hud()), Some(Lesson::Scout));
        game.quick_select(QuickSelect::Unit(UnitKind::Scout));
        game.field_order(FieldOrder::Explore);
        time(&mut game, 32);
        place_suggestion(&mut game, BuildingKind::City);
        time(&mut game, 62);
        assert_eq!(next(&game.hud()), Some(Lesson::Classical));
        game.pending_commands.push(Command::AdvanceAge);
        time(&mut game, 32);
        place_suggestion(&mut game, BuildingKind::Granary);
        time(&mut game, 35);
        assert!(game.hud().player_won);
        assert_eq!(next(&game.hud()), None);
    }
}
