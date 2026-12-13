mod moments;
pub(crate) use moments::{Highlight, Moment};

use super::{MatchState, checkpoint};
use rise_core::{Command, FactionId, Tick, World, sim::TickReport};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Clone, Serialize, Deserialize)]
struct Frame {
    at: Tick,
    orders: Orders,
}

#[derive(Clone, Serialize, Deserialize)]
enum Orders {
    Planned(FactionId, Vec<Command>),
    Turn(Vec<(FactionId, Command)>),
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Recording {
    start: World,
    frames: Vec<Frame>,
    moments: Vec<Moment>,
    snapshots: Vec<(Tick, Vec<u8>)>,
    spacing: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Replay {
    film: Box<Recording>,
    viewer: FactionId,
    end: Tick,
    checksum: [u8; 32],
}

pub(crate) struct Playback {
    replay: Replay,
    cursor: usize,
    pub(crate) game: MatchState,
    pub(crate) moments: Rc<[Moment]>,
}

impl Recording {
    fn playable_start(&self, end: Tick) -> Option<Tick> {
        (self.start.tick < end && self.start.winner.is_none()).then_some(self.start.tick)
    }

    pub(super) fn begin(world: &World) -> Box<Self> {
        Box::new(Self {
            start: world.clone(),
            frames: Vec::new(),
            moments: Vec::new(),
            snapshots: Vec::new(),
            spacing: u64::from(15 * rise_core::TICKS_PER_SECOND),
        })
    }

    pub(super) fn capture(&mut self, world: &World) -> Result<(), &'static str> {
        if world.winner.is_some()
            || !world
                .tick
                .0
                .saturating_sub(self.start.tick.0)
                .is_multiple_of(self.spacing.max(1))
        {
            return Ok(());
        }
        self.snapshots
            .push((world.tick, checkpoint::compress(world)?));
        if self.snapshots.len() >= 32 {
            self.spacing = self.spacing.max(1).saturating_mul(2);
            self.snapshots.retain(|(time, _)| {
                time.0
                    .saturating_sub(self.start.tick.0)
                    .is_multiple_of(self.spacing)
            });
        }
        Ok(())
    }

    pub(super) fn plan(&mut self, at: Tick, owner: FactionId, commands: Vec<Command>) {
        self.frames.push(Frame {
            at,
            orders: Orders::Planned(owner, commands),
        });
    }

    pub(super) fn turn(&mut self, at: Tick, commands: &[(FactionId, Command)]) {
        if !commands.is_empty() {
            self.frames.push(Frame {
                at,
                orders: Orders::Turn(commands.to_vec()),
            });
        }
    }
}

impl MatchState {
    pub(super) fn replay_start(&self) -> Option<Tick> {
        self.world.winner?;
        self.recording.as_ref()?.playable_start(self.world.tick)
    }

    pub(crate) fn replay(&self) -> Option<Replay> {
        self.replay_start()?;
        let film = self.recording.as_ref()?;
        Some(Replay {
            film: film.clone(),
            viewer: self.local_faction,
            end: self.world.tick,
            checksum: self.world.checksum(),
        })
    }
}

impl Replay {
    pub(crate) fn open(mut self) -> Result<Playback, &'static str> {
        let start = &self.film.start;
        if !start.factions.contains_key(&self.viewer)
            || self.film.playable_start(self.end).is_none()
        {
            return Err("This replay has no playable turns.");
        }
        let game = MatchState::from_world(start.clone(), self.viewer, Vec::new());
        let moments = std::mem::take(&mut self.film.moments).into();
        Ok(Playback {
            game,
            replay: self,
            cursor: 0,
            moments,
        })
    }
}

impl Playback {
    pub(crate) fn start(&self) -> Tick {
        self.replay.film.start.tick
    }

    pub(crate) fn end(&self) -> Tick {
        self.replay.end
    }

    pub(crate) fn position(&self) -> Tick {
        self.game.world.tick
    }

    pub(crate) fn seek_from_nearest(&mut self, target: Tick) -> Result<(), &'static str> {
        let film = &self.replay.film;
        let nearest = film
            .snapshots
            .iter()
            .rev()
            .find(|(tick, _)| *tick <= target);
        let time = nearest.map_or(film.start.tick, |(t, _)| *t);
        if (time..=target).contains(&self.position()) {
            return Ok(());
        }
        let snapshot = match nearest {
            Some((_, payload)) => checkpoint::expand(payload)?,
            None => film.start.clone(),
        };
        if snapshot.tick != time || snapshot.winner.is_some() {
            return Err("This replay contains an invalid snapshot.");
        }
        self.cursor = film.frames.partition_point(|frame| frame.at < time);
        self.game.resync_world(snapshot);
        Ok(())
    }

    pub(crate) fn watch(&mut self, viewer: FactionId) {
        if !self.game.world.factions.contains_key(&viewer) {
            return;
        }
        self.game.local_faction = viewer;
        self.game.selected.clear();
        self.game.battle = rise_render::battle::BattleView::for_world(&self.game.world, viewer);
        self.game.bulletins.clear();
        self.game.clear_hover();
        if let Some(city) = super::home_city(&self.game.world, viewer) {
            self.game.camera.focus_world(city.center());
        }
    }

    pub(crate) fn advance(&mut self) -> Result<(), &'static str> {
        if self.position() >= self.end() {
            return Ok(());
        }
        let events = self.run_frame();
        let now = self.position();
        if now == self.end() && self.game.world.checksum() != self.replay.checksum {
            return Err("Replay ended with a different result from the original match.");
        }
        if now < self.end() && self.game.world.winner.is_some() {
            return Err("Replay diverged before the end of this match.");
        }
        self.game.apply_report(events);
        Ok(())
    }

    fn run_frame(&mut self) -> TickReport {
        let game = &mut self.game;
        while let Some(frame) = self.replay.film.frames.get(self.cursor)
            && frame.at == game.world.tick
        {
            self.cursor += 1;
            match &frame.orders {
                Orders::Planned(actor, commands) => game.apply_plans(*actor, commands),
                Orders::Turn(commands) => return game.world.step(commands),
            }
        }
        game.world.step(&[])
    }
}

#[cfg(test)]
mod tests;
