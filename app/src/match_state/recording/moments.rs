use super::Recording;
use rise_core::{
    Age, BuildingKind, FactionId, ResearchProject, TICKS_PER_SECOND, Tick, Vec2, WonderKind, World,
    sim::{Event, Impact, TickReport, WonderEvent},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Highlight {
    City,
    Wonder(WonderKind),
    Advance(Age),
    Battle,
    Breach,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Moment {
    pub(crate) tick: Tick,
    pub(crate) owner: FactionId,
    pub(crate) place: Vec2,
    pub(crate) kind: Highlight,
}

impl Recording {
    pub(in crate::match_state) fn observe(&mut self, world: &World, report: &TickReport) {
        for (owner, event) in &report.events {
            if let Some((kind, place)) = development(world, *owner, event) {
                self.moments.push(Moment {
                    tick: world.tick,
                    owner: *owner,
                    kind,
                    place,
                });
            }
        }
        if let Some(hit) = report.strikes.iter().find(|s| s.impact == Impact::Breached) {
            self.moments.push(Moment {
                tick: world.tick,
                owner: hit.attacker.owner,
                kind: Highlight::Breach,
                place: hit.target.pos,
            });
        } else if let Some(hit) = report.strikes.first()
            && !self.recent_battle(world.tick)
        {
            self.moments.push(Moment {
                tick: world.tick,
                owner: hit.attacker.owner,
                kind: Highlight::Battle,
                place: hit.target.pos,
            });
        }
    }

    fn recent_battle(&self, tick: Tick) -> bool {
        let start = tick.0.saturating_sub(u64::from(45 * TICKS_PER_SECOND));
        self.moments
            .iter()
            .rev()
            .take_while(|m| m.tick.0 > start)
            .any(|m| matches!(m.kind, Highlight::Battle | Highlight::Breach))
    }
}

fn development(world: &World, owner: FactionId, event: &Event) -> Option<(Highlight, Vec2)> {
    if let Event::Discovered(ResearchProject::AdvanceTo(age)) = event {
        let home = super::super::home_city(world, owner)?;
        return Some((Highlight::Advance(*age), home.center()));
    }
    if let Event::Wonder(kind, WonderEvent::Complete(site)) = event {
        return Some((
            Highlight::Wonder(*kind),
            world.buildings.get(site)?.center(),
        ));
    }
    if let Event::Constructed(id) = event {
        let building = world.buildings.get(id)?;
        if building.kind == BuildingKind::City {
            return Some((Highlight::City, building.center()));
        }
    }
    None
}
