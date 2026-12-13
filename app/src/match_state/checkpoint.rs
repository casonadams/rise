use super::{
    MatchState,
    recording::{Recording, Replay},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::storage::Storage;
use rise_core::crown::{Expedition, Reign};
use rise_core::{Command, EntityId, FactionId, World, ai::Difficulty};
use serde::{Deserialize, Serialize};

const FIRST_SEAT_FORMAT: u8 = 18;
const SEAT_FORMAT: u8 = 19;
const FORMAT: u8 = 20;
const REPLAY_FORMAT: u8 = 5;
const REPLAY_KEY: &str = "rise.replay";
const FIRST_REIGN_FORMAT: u8 = 8;
const REIGN_FORMAT: u8 = 9;
const CAMPAIGN_KEY: &str = "rise.crown";
const FULL: &str = "Browser storage is full. The match could not be saved.";
const CORRUPT: &str = "This save is damaged or from an incompatible version of Rise.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveSlot {
    Automatic,
    First,
    Second,
    Third,
    Fourth,
}

impl SaveSlot {
    pub(crate) const MANUAL: [Self; 4] = [Self::First, Self::Second, Self::Third, Self::Fourth];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Autosave",
            Self::First => "Slot 1",
            Self::Second => "Slot 2",
            Self::Third => "Slot 3",
            Self::Fourth => "Slot 4",
        }
    }

    const fn key(self) -> &'static str {
        match self {
            Self::Automatic => "rise.autosave",
            Self::First => "rise.save",
            Self::Second => "rise.save.2",
            Self::Third => "rise.save.3",
            Self::Fourth => "rise.save.4",
        }
    }

    pub(crate) fn exists(self) -> bool {
        Storage::get_all_keys().iter().any(|key| key == self.key())
    }

    pub(crate) fn delete(self) {
        Storage::remove_item(self.key());
    }

    pub(crate) fn write(self, state: &MatchState) -> Result<(), &'static str> {
        if let Some(expedition) = &state.expedition {
            return Archive::Field(expedition.clone(), Box::new(state.snapshot())).write();
        }
        Storage::set_item(self.key(), state.encode_checkpoint()?).map_err(|_| FULL)
    }

    pub(crate) fn read(self) -> Result<MatchState, &'static str> {
        let data = Storage::get_item(self.key()).ok_or("This save is no longer available.")?;
        MatchState::decode_checkpoint(&data)
    }
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    world: World,
    difficulty: Difficulty,
    camera: [f32; 3],
    selected: Vec<EntityId>,
    groups: [Vec<EntityId>; 10],
    pending: Vec<Command>,
    history: rise_render::history::History,
    formation: rise_core::sim::Formation,
    recording: Option<Box<Recording>>,
}

impl Snapshot {
    fn restart_recording(&mut self) {
        // Older command streams predate trade roads and can diverge under the new movement rules.
        if self.recording.is_some() {
            self.recording = Some(Recording::begin(&self.world));
        }
    }
}

#[derive(Serialize, Deserialize)]
enum Archive {
    Chart(Reign),
    Field(Expedition, Box<Snapshot>),
}

pub(crate) enum Voyage {
    Chart(Reign),
    Field(Box<MatchState>),
}

impl Archive {
    fn write(&self) -> Result<(), &'static str> {
        Storage::set_item(CAMPAIGN_KEY, pack(REIGN_FORMAT, self)?).map_err(|_| FULL)
    }

    fn decode(data: &str) -> Result<Self, &'static str> {
        read_archive(data, |version, payload| match version {
            REIGN_FORMAT => expand(payload),
            FIRST_REIGN_FORMAT => {
                let mut archive = expand(payload)?;
                if let Self::Field(_, snapshot) = &mut archive {
                    snapshot.restart_recording();
                }
                Ok(archive)
            }
            _ => Err(CORRUPT),
        })
    }

    fn restore(self) -> Result<Voyage, &'static str> {
        match self {
            Self::Chart(state) => Ok(Voyage::Chart(state)),
            Self::Field(order, snapshot) => {
                if !order.matches(&snapshot.world)
                    || snapshot.difficulty != order.origin().difficulty()
                {
                    return Err(CORRUPT);
                }
                let mut game = MatchState::restore(*snapshot, rise_core::sim::CAMPAIGN_PLAYER)?;
                game.expedition = Some(order);
                Ok(Voyage::Field(Box::new(game)))
            }
        }
    }
}

impl Voyage {
    pub(crate) fn exists() -> bool {
        Storage::get_item(CAMPAIGN_KEY).is_some()
    }

    pub(crate) fn write_chart(state: &Reign) -> Result<(), &'static str> {
        Archive::Chart(state.clone()).write()
    }

    pub(crate) fn read() -> Result<Option<Self>, &'static str> {
        Storage::get_item(CAMPAIGN_KEY)
            .map(|s| Archive::decode(&s)?.restore())
            .transpose()
    }
}

impl Replay {
    pub(crate) fn exists() -> bool {
        Storage::get_all_keys().iter().any(|k| k == REPLAY_KEY)
    }

    pub(crate) fn write(&self) -> Result<(), &'static str> {
        Storage::set_item(REPLAY_KEY, pack(REPLAY_FORMAT, self)?)
            .map_err(|_| "No room for the match replay. Free a save slot to keep the next one.")
    }

    pub(crate) fn read() -> Result<Self, &'static str> {
        let data = Storage::get_item(REPLAY_KEY).ok_or("There is no saved replay.")?;
        unpack(REPLAY_FORMAT, &data)
            .map_err(|_| "This replay is damaged or incompatible with this version of Rise.")
    }
}

const MAX_DECODED: usize = 8 * 1024 * 1024;

pub(super) fn compress(data: &impl Serialize) -> Result<Vec<u8>, &'static str> {
    let bytes = postcard::to_allocvec(data).map_err(|_| "Could not serialize this match.")?;
    if bytes.len() > MAX_DECODED {
        return Err("This match is too large to archive.");
    }
    Ok(miniz_oxide::deflate::compress_to_vec(&bytes, 1))
}

pub(super) fn expand<T: serde::de::DeserializeOwned>(payload: &[u8]) -> Result<T, &'static str> {
    let raw = miniz_oxide::inflate::decompress_to_vec_with_limit(payload, MAX_DECODED)
        .map_err(|_| CORRUPT)?;
    postcard::from_bytes(&raw).map_err(|_| CORRUPT)
}

fn pack(format: u8, data: &impl Serialize) -> Result<String, &'static str> {
    let payload = compress(data)?;
    let mut bytes = vec![format];
    bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
    bytes.extend_from_slice(&payload);
    Ok(STANDARD.encode(bytes))
}

fn unpack<T: serde::de::DeserializeOwned>(format: u8, encoded: &str) -> Result<T, &'static str> {
    read_archive(encoded, |version, payload| {
        if version != format {
            return Err(CORRUPT);
        }
        expand(payload)
    })
}

fn read_archive<T>(
    encoded: &str,
    decode: impl FnOnce(u8, &[u8]) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let bytes = STANDARD.decode(encoded).map_err(|_| CORRUPT)?;
    let (&version, rest) = bytes.split_first().ok_or(CORRUPT)?;
    let (checksum, payload) = rest.split_at_checked(blake3::OUT_LEN).ok_or(CORRUPT)?;
    if checksum != blake3::hash(payload).as_bytes() {
        return Err(CORRUPT);
    }
    decode(version, payload)
}

impl MatchState {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            world: self.world.clone(),
            difficulty: self.difficulty,
            camera: [self.camera.center_x, self.camera.center_y, self.camera.zoom],
            selected: self.selected.clone(),
            groups: self.groups.clone(),
            pending: self.pending_commands.clone(),
            history: self.history.as_ref().clone(),
            formation: self.formation,
            recording: self.recording.clone(),
        }
    }

    fn encode_checkpoint(&self) -> Result<String, &'static str> {
        pack(FORMAT, &(self.local_faction, self.snapshot()))
    }

    fn decode_checkpoint(encoded: &str) -> Result<Self, &'static str> {
        read_archive(encoded, |format, payload| {
            let (player, mut save): (FactionId, Snapshot) = match format {
                FIRST_SEAT_FORMAT => (FactionId(0), expand(payload)?),
                SEAT_FORMAT | FORMAT => expand(payload)?,
                _ => return Err(CORRUPT),
            };
            if format != FORMAT {
                save.restart_recording();
            }
            Self::restore(save, player)
        })
    }

    fn restore(save: Snapshot, player: FactionId) -> Result<Self, &'static str> {
        if !save.world.factions.contains_key(&player)
            || (save.world.chapter().is_some() && player != rise_core::sim::CAMPAIGN_PLAYER)
            || !save.camera.into_iter().all(f32::is_finite)
        {
            return Err(CORRUPT);
        }
        let mut state = Self::single_player(save.world, save.difficulty, player);
        [
            state.camera.center_x,
            state.camera.center_y,
            state.camera.zoom,
        ] = save.camera;
        state
            .camera
            .constrain(state.world.map.width, state.world.map.height);
        state.camera.zoom_by(1.);
        state.selected = save.selected;
        state.groups = save.groups;
        state.formation = save.formation;
        state.recording = save.recording;
        state.pending_commands = save.pending;
        state.history = save.history.into();
        state.prune_selection();
        Ok(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::QuickSelect;
    use rise_core::{Nation, TechTrack};

    #[test]
    fn a_campaign_round_trips_the_chart_and_its_battle_separately_from_skirmishes()
    -> Result<(), &'static str> {
        use rise_core::crown::{Funding, Province};
        let origin = Reign::new(704, Nation::Persia, Difficulty::Relaxed);
        let order = origin
            .launch(Province::TwinFalls, Funding::Patronage)
            .unwrap();
        let mut game = MatchState::crossing(order.clone(), "Ada");
        game.quick_select(QuickSelect::IdleCitizen);
        for _ in 0..126 {
            game.tick_solo();
        }
        let save = Archive::Field(order.clone(), Box::new(game.snapshot()));
        let data = pack(REIGN_FORMAT, &save)?;
        assert!(MatchState::decode_checkpoint(&data).is_err());
        let Voyage::Field(mut loaded) = unpack::<Archive>(REIGN_FORMAT, &data)?.restore()? else {
            return Err("Missing expedition");
        };
        let earlier = pack(FIRST_REIGN_FORMAT, &save)?;
        let Voyage::Field(mut old) = Archive::decode(&earlier)?.restore()? else {
            return Err("Missing earlier expedition");
        };
        assert_eq!(old.world, game.world);
        old.tick_solo();
        old.world.winner = Some(old.local_faction);
        assert_eq!(old.replay_start(), Some(game.world.tick));
        assert_eq!(loaded.expedition, Some(order.clone()));
        assert_eq!(game.selected, loaded.selected);
        for _ in 0..64 {
            loaded.tick_solo();
            game.tick_solo();
        }
        assert_eq!(loaded.world.checksum(), game.world.checksum());
        loaded.world.winner = Some(FactionId(0));
        let advanced = order.finish(&loaded.world).unwrap();
        let chart = pack(REIGN_FORMAT, &Archive::Chart(advanced.clone()))?;
        let Voyage::Chart(restored) = unpack::<Archive>(REIGN_FORMAT, &chart)?.restore()? else {
            return Err("Missing chart");
        };
        assert_eq!(advanced, restored);
        assert_eq!(restored.season(), 2);
        let rejected = Archive::Field(
            origin.launch(Province::Haven, Funding::Standard).unwrap(),
            Box::new(game.snapshot()),
        );
        assert!(rejected.restore().is_err());
        Ok(())
    }

    fn fourth_seat_match() -> MatchState {
        use rise_core::sim::{PRESTIGE_SECONDS, VictoryRule};
        let mut setup = crate::skirmish::SoloSetup::new(Nation::Greece);
        setup.settings.victory = VictoryRule::Prestige;
        setup.cycle_teams();
        let chair = setup.seats().nth(3).unwrap();
        setup.take_seat(chair);
        let player = chair.id();
        let mut game = MatchState::skirmish(89, "Delta", setup);
        game.world.tick = rise_core::Tick(u64::from(
            (PRESTIGE_SECONDS - 12) * rise_core::TICKS_PER_SECOND,
        ));
        assert_eq!(game.local_faction, player);
        assert_eq!(game.world.factions[&player].nation, Nation::Greece);
        let city = game
            .world
            .buildings
            .values()
            .find(|b| b.owner == player && b.kind == rise_core::BuildingKind::City)
            .unwrap();
        let (x, y) = city.tile;
        assert_eq!(
            (game.camera.center_x, game.camera.center_y),
            (x as f32, y as f32)
        );
        game
    }

    #[test]
    fn a_chosen_start_survives_saving_rematches_and_replay() {
        let mut game = fourth_seat_match();
        let player = game.local_faction;
        game.quick_select(QuickSelect::Unit(rise_core::UnitKind::Scout));
        game.assign_group(1);
        for _ in 0..45 {
            game.tick_solo();
        }
        let mut restored =
            MatchState::decode_checkpoint(&game.encode_checkpoint().unwrap()).unwrap();
        for state in [&game, &restored, &game.rematch()] {
            assert_eq!(state.local_faction, player);
            assert_eq!(state.world.factions[&player].name, "Delta");
            assert_eq!(
                state.ai_factions,
                [FactionId(0), FactionId(1), FactionId(2)]
            );
        }
        assert_eq!(restored.groups, game.groups);
        assert_eq!(restored.selected, game.selected);
        assert_eq!(game.selected.len(), 1);
        assert_eq!(game.world.units[&game.selected[0]].owner, player);
        for _ in 0..240 {
            game.tick_solo();
            restored.tick_solo();
        }
        assert_eq!(game.world.checksum(), restored.world.checksum());
        let mut playback = restored.replay().unwrap().open().unwrap();
        assert_eq!(playback.game.local_faction, player);
        while playback.position() < playback.end() {
            playback.advance().unwrap();
        }
        assert_eq!(playback.game.world.checksum(), game.world.checksum());
    }

    #[test]
    fn previous_saves_use_the_first_seat_and_invalid_commanders_are_rejected() {
        let game = MatchState::solo(22, "River", Nation::Greece);
        let legacy = pack(FIRST_SEAT_FORMAT, &game.snapshot()).unwrap();
        let loaded = MatchState::decode_checkpoint(&legacy).unwrap();
        assert_eq!(loaded.local_faction, FactionId(0));
        assert_eq!(loaded.world, game.world);
        let invalid = pack(FORMAT, &(FactionId(63), game.snapshot())).unwrap();
        assert!(MatchState::decode_checkpoint(&invalid).is_err());
        let chapter = MatchState::campaign(rise_core::sim::Chapter::Landfall, "Delta");
        let swapped = pack(FORMAT, &(FactionId(1), chapter.snapshot())).unwrap();
        assert!(MatchState::decode_checkpoint(&swapped).is_err());
    }

    #[test]
    fn earlier_matches_resume_on_the_correct_seat_with_a_fresh_recording() {
        let mut game = fourth_seat_match();
        for _ in 0..45 {
            game.tick_solo();
        }
        let saved = game.world.tick;
        let encoded = pack(SEAT_FORMAT, &(game.local_faction, game.snapshot())).unwrap();
        let mut loaded = MatchState::decode_checkpoint(&encoded).unwrap();
        assert_eq!(loaded.world, game.world);
        assert_eq!(loaded.local_faction, game.local_faction);
        assert_eq!(loaded.history, game.history);
        for _ in 0..240 {
            loaded.tick_solo();
        }
        let mut playback = loaded.replay().unwrap().open().unwrap();
        assert_eq!(playback.start(), saved);
        while playback.position() < playback.end() {
            playback.advance().unwrap();
        }
        assert_eq!(playback.game.world, loaded.world);
    }

    #[test]
    fn free_play_keeps_plans_and_history_without_recording_an_unending_replay() {
        use crate::skirmish::{MapNumber, SoloSetup};
        let map = MapNumber::read("004211").unwrap();
        let plan = SoloSetup::new(Nation::Greece).free_play(map);
        let mut game = MatchState::free_play(plan, "Helen");
        let initial = game.world.clone();
        game.quick_select(QuickSelect::Unit(rise_core::UnitKind::Scout));
        game.assign_group(2);
        game.pending_commands
            .push(Command::research(TechTrack::Science));
        game.plan_solo();
        assert!(game.recording.is_none());
        for _ in 0..246 {
            game.tick_solo();
        }
        let saved = game.encode_checkpoint().unwrap();
        let mut resumed = MatchState::decode_checkpoint(&saved).unwrap();
        assert!(resumed.world.is_free_play());
        assert!(resumed.ai_factions.is_empty());
        assert!(resumed.recording.is_none());
        assert_eq!(game.groups, resumed.groups);
        assert_eq!(resumed.rematch().world, initial);
        assert_eq!(game.history, resumed.history);
        let report = resumed.standings().report.unwrap();
        assert!(report.history.samples().len() > 1);
        assert!(report.replay_start.is_none());
        for _ in 0..350 {
            game.tick_solo();
            resumed.tick_solo();
        }
        assert_eq!(resumed.world.factions[&game.local_faction].tech.science, 1);
        assert_eq!(game.world, resumed.world);
        assert!(resumed.recording.is_none());
    }

    #[test]
    fn resume_keeps_orders_groups_camera_and_ai_in_lockstep() {
        let mut game = MatchState::solo(12, "River", Nation::Persia);
        game.quick_select(QuickSelect::Unit(rise_core::UnitKind::Scout));
        game.assign_group(2);
        game.camera.zoom_by(1.25);
        for _ in 0..281 {
            game.tick_solo();
        }
        game.pending_commands
            .push(Command::research(TechTrack::Civic));
        let encoded = game.encode_checkpoint().unwrap();
        let mut restored = MatchState::decode_checkpoint(&encoded).unwrap();
        assert_eq!(restored.camera.zoom, game.camera.zoom);
        assert_eq!(restored.groups, game.groups);
        assert_eq!(restored.selected, game.selected);
        assert_eq!(restored.difficulty, game.difficulty);
        assert!(game.history.samples().len() > 1);
        assert_eq!(restored.history, game.history);
        assert_eq!(restored.world, game.world);
        for _ in 0..2400 {
            game.tick_solo();
            restored.tick_solo();
        }
        assert_eq!(restored.world.checksum(), game.world.checksum());
    }

    #[test]
    fn saving_an_active_crew_retains_progress_and_workers_return_to_the_same_jobs() {
        use rise_core::{BuildingKind, Order};
        let mut game = MatchState::solo(7, "River", Nation::Rome);
        let owner = game.local_faction;
        game.world.factions.get_mut(&owner).unwrap().tech.commerce = 1;
        let jobs = game
            .world
            .units
            .values()
            .filter(|u| u.owner == owner && matches!(u.order, Order::Work(_)))
            .take(2)
            .map(|u| (u.id, u.order))
            .collect::<Vec<_>>();
        let tile = (11, 9);
        game.pending_commands = vec![
            Command::Construct {
                builder: jobs[0].0,
                kind: BuildingKind::Market,
                tile,
            },
            Command::assist(jobs[1].0, tile),
        ];
        game.plan_solo();
        for _ in 0..137 {
            game.tick_solo();
        }
        let active = game.world.building_work(owner).next().unwrap();
        assert_eq!(active.on_site, 2);
        let mut restored =
            MatchState::decode_checkpoint(&game.encode_checkpoint().unwrap()).unwrap();
        assert_eq!(restored.world.building_work(owner).next(), Some(active));
        for _ in 0..active.ticks_left {
            game.tick_solo();
            restored.tick_solo();
        }
        assert!(restored.world.building_work(owner).next().is_none());
        assert_eq!(game.world.checksum(), restored.world.checksum());
        for (id, order) in jobs {
            assert_eq!(restored.world.units[&id].order, order);
        }
    }

    #[test]
    fn truncated_damaged_and_incompatible_saves_are_rejected() {
        let encoded = MatchState::solo(1, "Home", Nation::Rome)
            .encode_checkpoint()
            .unwrap();
        assert!(MatchState::decode_checkpoint(&encoded[..encoded.len() - 8]).is_err());
        let mut bytes = STANDARD.decode(encoded).unwrap();
        bytes[0] += 1;
        assert!(MatchState::decode_checkpoint(&STANDARD.encode(&bytes)).is_err());
        bytes[0] = FORMAT;
        bytes[35] ^= 0x80;
        assert!(MatchState::decode_checkpoint(&STANDARD.encode(bytes)).is_err());
    }
}
