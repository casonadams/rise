use super::{CommandMode, MatchState};
use rise_core::{
    Age, EntityId, FactionId, ResearchProject, TICKS_PER_SECOND, TechTrack, World,
    sim::{AID_SIZE, Event, FlightEvent, TickReport},
};

const KEEP_TICKS: u64 = 9 * TICKS_PER_SECOND as u64;
const MAX_BULLETINS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Milestone {
    Era(Age),
    Technology(TechTrack, u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Subject {
    News,
    Flight(FlightEvent),
    Study(Milestone),
    Goal(rise_core::sim::Victory),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bulletin {
    pub(crate) title: String,
    pub(crate) target: Option<EntityId>,
    subject: Subject,
    until: u64,
}

impl Bulletin {
    pub(crate) fn goal(&self) -> Option<rise_core::sim::Victory> {
        match self.subject {
            Subject::Goal(goal) => Some(goal),
            Subject::Flight(_) | Subject::Study(_) | Subject::News => None,
        }
    }

    pub(crate) fn discovery(&self) -> Option<Milestone> {
        match self.subject {
            Subject::Study(goal) => Some(goal),
            Subject::Flight(_) | Subject::News | Subject::Goal(_) => None,
        }
    }

    fn flight(&self) -> Option<&FlightEvent> {
        match &self.subject {
            Subject::Flight(event) => Some(event),
            Subject::Study(_) | Subject::News | Subject::Goal(_) => None,
        }
    }
}

impl MatchState {
    pub(crate) fn update_hud(&mut self, prior: &super::Standings) -> super::HudState {
        let mut next = self.hud();
        if next.standings.free_play.is_some() {
            for goal in next.standings.milestones_since(prior) {
                self.announce(
                    format!("{} milestone reached", goal.label()),
                    None,
                    Subject::Goal(goal),
                );
            }
            next.bulletins = self.recent_events();
        }
        next
    }

    pub(super) fn take_over_seats(&mut self, factions: &[FactionId]) {
        for &faction in factions {
            let Some(side) = self.world.factions.get(&faction) else {
                continue;
            };
            if faction == self.local_faction || self.ai_factions.contains(&faction) {
                continue;
            }
            self.ai_factions.push(faction);
            self.ai_factions.sort_unstable();
            self.announce(
                format!(
                    "{} left  ·  AI now controls the {}",
                    side.name,
                    side.nation.spec().name
                ),
                None,
                Subject::News,
            );
        }
    }

    pub(super) fn replay_problem(&mut self, problem: &str) {
        self.announce(
            format!("Replay snapshot skipped. {problem}"),
            None,
            Subject::News,
        );
    }

    fn announce(&mut self, title: String, target: Option<EntityId>, subject: Subject) {
        self.bulletins.push_front(Bulletin {
            title,
            target,
            subject,
            until: self.world.tick.0 + KEEP_TICKS,
        });
        self.bulletins.truncate(MAX_BULLETINS);
    }

    pub(super) fn report_events(&mut self, report: &TickReport) {
        let now = self.world.tick.0;
        self.bulletins.retain(|entry| entry.until > now);
        for (source, event) in &report.events {
            let Some((title, target, subject)) =
                describe(&self.world, self.local_faction, *source, event)
            else {
                continue;
            };
            self.announce(title, target, subject);
        }
    }

    pub(super) fn recent_events(&self) -> Vec<Bulletin> {
        if self.world.winner.is_some() || self.command_mode != CommandMode::Select {
            return Vec::new();
        }
        self.bulletins
            .iter()
            .filter(|item| {
                item.flight().is_some()
                    || item
                        .target
                        .is_none_or(|id| self.known_position(id).is_some())
            })
            .cloned()
            .collect()
    }

    pub(crate) fn known_position(&self, id: EntityId) -> Option<rise_core::Vec2> {
        self.own_position(id).or_else(|| self.landmark_position(id))
    }

    fn landmark_position(&self, id: EntityId) -> Option<rise_core::Vec2> {
        self.world
            .known_landmarks(self.local_faction)
            .find_map(|(site, _)| (site.id == id).then_some(site.pos))
    }

    pub(crate) fn own_position(&self, id: EntityId) -> Option<rise_core::Vec2> {
        self.world
            .units
            .get(&id)
            .filter(|unit| unit.owner == self.local_faction)
            .map(|u| u.pos)
            .or_else(|| {
                self.world
                    .buildings
                    .get(&id)
                    .filter(|site| site.owner == self.local_faction)
                    .map(rise_core::sim::Building::center)
            })
    }

    pub(super) fn follow_bulletin(&mut self, id: EntityId) {
        let arrived = self
            .bulletins
            .iter()
            .find(|b| b.target == Some(id))
            .and_then(Bulletin::flight);
        let Some((event, flight)) = arrived.zip(self.world.flight(id)) else {
            self.visit_arrival(id);
            return;
        };
        let (destination, party) = match event {
            FlightEvent::Surveying | FlightEvent::SuppliesLanded => (flight.destination(), None),
            FlightEvent::Deployed(group) => (flight.destination(), Some(group)),
            FlightEvent::Returned(group) => (flight.origin(), Some(group)),
        };
        if let Some(group) = party {
            self.selected = group
                .iter()
                .copied()
                .filter(|&unit| self.own_position(unit).is_some())
                .collect();
        }
        self.camera.focus_world(destination);
        self.bulletins.retain(|b| b.target != Some(id));
        self.cancel_mode();
    }

    pub(crate) fn visit_arrival(&mut self, id: EntityId) {
        if let Some(pos) = self.landmark_position(id) {
            self.bulletins.retain(|entry| entry.target != Some(id));
            self.camera.map = rise_render::MapMode::Inset;
            self.camera.focus_world(pos);
            self.cancel_mode();
        } else if let Some(pos) = self.own_position(id) {
            self.bulletins.retain(|entry| entry.target != Some(id));
            self.select_at(id, pos);
        }
    }
}

fn describe(
    world: &World,
    local: FactionId,
    source: FactionId,
    event: &Event,
) -> Option<(String, Option<EntityId>, Subject)> {
    if local != source
        && !matches!(event, Event::Wonder(..))
        && !matches!(event, Event::Aid{recipient,..} if *recipient==local)
    {
        return None;
    }
    let state = world.factions.get(&local)?;
    let (title, target) = match *event {
        Event::Wonder(kind, event) => return wonder_news(world, local, source, kind, event),
        Event::Surveyed { site, reward } => Some((
            format!(
                "{}   ·   +{reward} {}",
                site.kind.name(),
                site.kind.resource().label()
            ),
            Some(site.id),
        )),
        Event::Trained(id) => {
            let label = world.units.get(&id)?.kind.spec_in(state.age).label;
            Some((format!("{label} ready"), Some(id)))
        }
        Event::Constructed(id) => {
            let label = world.buildings.get(&id)?.kind.spec().label;
            Some((format!("{label} complete"), Some(id)))
        }
        Event::Refunded(kind) => Some((
            format!("{} canceled · Cost refunded", kind.spec().label),
            None,
        )),
        Event::Flight { field, ref event } => {
            return Some((
                flight_news(event),
                Some(field),
                Subject::Flight(event.clone()),
            ));
        }
        Event::Pact {
            partner,
            terms,
            event,
        } => {
            let title = pact_news(&world.factions.get(&partner)?.name, terms, event);
            Some((title, None))
        }
        Event::Adopted(law) => Some((format!("{} adopted", law.label()), None)),
        Event::Discovered(project) => return Some(discovery(state, project)),
        Event::Aid {
            recipient,
            resource,
        } => {
            let message = aid_news(world, local, source, recipient, resource)?;
            Some((message, None))
        }
    }?;
    Some((title, target, Subject::News))
}

fn aid_news(
    world: &World,
    local: FactionId,
    source: FactionId,
    recipient: FactionId,
    resource: rise_core::ResourceKind,
) -> Option<String> {
    let goods = resource.label();
    Some(if recipient == local {
        format!(
            "{} sent {AID_SIZE} {goods}",
            world.factions.get(&source)?.name
        )
    } else {
        format!(
            "Sent {AID_SIZE} {goods} to {}",
            world.factions.get(&recipient)?.name
        )
    })
}

fn discovery(
    state: &rise_core::Faction,
    project: ResearchProject,
) -> (String, Option<EntityId>, Subject) {
    let (title, subject) = match project {
        ResearchProject::AdvanceTo(age) => (
            format!("Entered the {}", age.label()),
            Subject::Study(Milestone::Era(age)),
        ),
        ResearchProject::Technology(t) => {
            let rank = state.tech.level(t);
            (
                format!("{} {rank} complete", t.label()),
                Subject::Study(Milestone::Technology(t, rank)),
            )
        }
        ResearchProject::Allegiance => ("Allegiance complete".into(), Subject::News),
    };
    (title, None, subject)
}

fn wonder_news(
    world: &World,
    local: FactionId,
    source: FactionId,
    kind: rise_core::WonderKind,
    event: rise_core::sim::WonderEvent,
) -> Option<(String, Option<EntityId>, Subject)> {
    use rise_core::sim::WonderEvent;
    let name = kind.spec().label;
    let builder = &world.factions.get(&source)?.name;
    let (title, target) = match event {
        WonderEvent::Started if source == local => (format!("{name} started"), None),
        WonderEvent::Started => (format!("{builder} started {name}"), None),
        WonderEvent::Complete(id) if source == local => (
            format!("{name} complete  ·  +{} points", kind.spec().points),
            Some(id),
        ),
        WonderEvent::Complete(_) => (format!("{builder} completed {name}"), None),
        WonderEvent::CityLost | WonderEvent::LostRace if source != local => return None,
        WonderEvent::LostRace => (format!("Outpaced on {name}  ·  Cost refunded"), None),
        WonderEvent::CityLost => (format!("{name} host breached  ·  Cost refunded"), None),
    };
    Some((title, target, Subject::News))
}

fn pact_news(
    name: &str,
    terms: rise_core::sim::Accord,
    event: rise_core::sim::PactEvent,
) -> String {
    use rise_core::sim::{PACT_NOTICE, PACT_SECONDS, PactEvent};
    let label = terms.label();
    match event {
        PactEvent::Signed => format!("{label} with {name} · {PACT_SECONDS}s"),
        PactEvent::Declined => format!("{name} · {label} declined"),
        PactEvent::Withdrawn => format!("{name} · Offer withdrawn"),
        PactEvent::Unanswered => format!("{name} · Offer expired"),
        PactEvent::Expiring => format!("{label} with {name} ends in {PACT_NOTICE}s"),
        PactEvent::Ended => format!("{name} · Hostilities resumed"),
    }
}

fn flight_news(event: &FlightEvent) -> String {
    match event {
        FlightEvent::Surveying => "Survey in progress".into(),
        FlightEvent::SuppliesLanded => "Supplies landed · Healing nearby allies".into(),
        FlightEvent::Deployed(group) => format!("Airlift complete · {} deployed", group.len()),
        FlightEvent::Returned(group) => format!("Landing site lost · {} returned", group.len()),
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        match_state::{MatchState, QuickSelect},
        skirmish::SoloSetup,
    };
    use rise_core::{
        BuildingKind, Command, FactionId, ManagementOrder, Nation, ResourceKind, TICKS_PER_SECOND,
        TechTrack, UnitKind,
    };

    #[test]
    fn free_play_signals_a_new_milestone_once_and_keeps_the_match_open() {
        use crate::skirmish::MapNumber;
        use rise_core::{
            Age, MAX_TECH_LEVEL,
            sim::{Opening, SCIENCE_LIBRARIES, Victory},
        };
        let mut setup = SoloSetup::new(Nation::Greece);
        setup.settings.opening = Opening::Industrial;
        let mut game =
            MatchState::free_play(setup.free_play(MapNumber::read("127").unwrap()), "Home");
        let owner = game.local_faction;
        let player = game.world.factions.get_mut(&owner).unwrap();
        player.age = Age::Information;
        player.tech.science = MAX_TECH_LEVEL;
        let before = game.hud();
        assert!(!before.standings.reached(Victory::Science));
        for _ in game.world.library_count(owner)..SCIENCE_LIBRARIES {
            let kind = BuildingKind::Library;
            let tile = rise_render::next_site(&game.world, owner, kind, (0, 0)).unwrap();
            game.pending_commands.push(Command::Build { kind, tile });
            game.plan_solo();
        }
        let reached = game.update_hud(&before.standings);
        let goals = |h: &crate::match_state::HudState| {
            h.bulletins
                .iter()
                .filter_map(|notice| notice.goal())
                .collect::<Vec<_>>()
        };
        assert_eq!(goals(&reached), [Victory::Science]);
        let repeated = game.update_hud(&reached.standings);
        assert_eq!(goals(&repeated), [Victory::Science]);
        for _ in 0..10 * TICKS_PER_SECOND {
            game.tick_solo();
        }
        let later = game.update_hud(&reached.standings);
        assert!(goals(&later).is_empty());
        assert!(later.standings.reached(Victory::Science));
        assert!(game.world.winner.is_none());
    }

    #[test]
    fn training_is_announced_once_and_a_visit_selects_only_owned_recruits() {
        let mut m = MatchState::solo(34, "Home", Nation::China);
        m.ai_factions.clear();
        m.quick_select(QuickSelect::Building(BuildingKind::City));
        m.queue_train(UnitKind::Citizen);
        m.plan_solo();
        assert!(m.hud().bulletins.is_empty());
        for _ in 0..20 * TICKS_PER_SECOND {
            m.tick_solo();
            if !m.bulletins.is_empty() {
                break;
            }
        }
        let arrivals = m.hud().bulletins;
        assert_eq!(arrivals.len(), 1);
        let id = arrivals[0].target.unwrap();
        assert_eq!(m.world.units[&id].kind, UnitKind::Citizen);
        m.visit_arrival(id);
        assert_eq!(m.selected, [id]);
        m.tick_solo();
        assert!(m.hud().bulletins.is_empty());
        let enemy = m
            .world
            .units
            .values()
            .find(|u| u.owner != m.local_faction)
            .unwrap()
            .id;
        m.visit_arrival(enemy);
        assert_eq!(m.selected, [id]);
    }

    #[test]
    fn private_research_and_trade_between_others_do_not_appear_in_the_feed() {
        let mut setup = SoloSetup::new(Nation::China);
        setup.cycle_teams();
        let mut m = MatchState::skirmish(9, "Home", setup);
        m.ai_factions.clear();
        let aid = |n| {
            Command::Manage(ManagementOrder::Aid {
                recipient: FactionId(n),
                resource: ResourceKind::Timber,
            })
        };
        m.step_match(&mut vec![
            (FactionId(1), aid(3)),
            (FactionId(2), aid(0)),
            (FactionId(1), Command::research(TechTrack::Civic)),
        ]);
        let news = m.hud().bulletins;
        assert_eq!(news.len(), 1);
        assert!(news[0].title.contains("sent 100 Timber"));
        for _ in 0..20 * TICKS_PER_SECOND {
            m.tick_solo();
            assert!(m.bulletins.iter().all(|b| b.title == news[0].title));
        }
        assert!(m.hud().bulletins.is_empty());
    }
}
