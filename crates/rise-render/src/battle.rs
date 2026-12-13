mod sound;
mod stance;
pub use sound::{ImpactSound, Soundscape};
use stance::{Stance, Workplaces};
use std::collections::BTreeMap;

use rise_core::sim::{Combatant, Impact, Labor, Strike, Subject, TickReport};
use rise_core::{Age, EntityId, FIXED_SCALE, FactionId, Tick, UnitKind, Vec2, Visibility, World};

use crate::IsoCamera;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Facing {
    Left,
    #[default]
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stride {
    #[default]
    Still,
    Walking,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motion {
    pub facing: Facing,
    pub stride: Stride,
}

impl Motion {
    fn turn(&mut self, from: Vec2, to: Vec2) {
        let shift = (to.x - from.x) - (to.y - from.y);
        self.facing = match shift.cmp(&0) {
            std::cmp::Ordering::Less => Facing::Left,
            std::cmp::Ordering::Greater => Facing::Right,
            std::cmp::Ordering::Equal => self.facing,
        };
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DamageNumber {
    pub damage: i32,
    pub life: f32,
    pub position: (f32, f32),
}

struct Footfall {
    from: Vec2,
    to: Vec2,
    tick: Tick,
}

const TRAIL_TICKS: u64 = 23;

pub struct Footprint {
    pub ground: Vec2,
    pub heading: Vec2,
    pub progress: f32,
}

struct Track {
    from: Vec2,
    to: Vec2,
    motion: Motion,
    labor: Option<Labor>,
    stance: Stance,
    prints: std::collections::VecDeque<Footfall>,
    impulse: Option<HitEffect>,
    traveled: f32,
    step: f32,
}

impl Track {
    fn stationary(pos: Vec2, offset: Vec2) -> Self {
        Self {
            from: pos,
            to: pos,
            motion: Motion::default(),
            labor: None,
            stance: Stance::at(offset),
            prints: std::collections::VecDeque::new(),
            impulse: None,
            traveled: 0.,
            step: 0.,
        }
    }

    fn arrive(&mut self, next: Vec2, offset: Vec2, tick: Tick) {
        if !self.to.within(next, FIXED_SCALE) {
            *self = Self::stationary(next, offset);
            return;
        }
        self.stance.approach(offset);
        self.from = self.to;
        self.to = next;
        // Both gait lengths divide ten tiles, so the phase wraps without drift.
        self.traveled = (self.traveled + self.step) % 10.;
        self.step = self.from.distance(next) as f32 / FIXED_SCALE as f32;
        self.motion.stride = if self.from == next {
            Stride::Still
        } else {
            Stride::Walking
        };
        self.motion.turn(self.from, next);
        self.prints
            .retain(|p| tick.0.saturating_sub(p.tick.0) < TRAIL_TICKS);
        if self.step > 0.
            && (self.traveled * 2.).floor() < ((self.traveled + self.step) * 2.).floor()
        {
            self.prints.push_back(Footfall {
                from: self.from,
                to: next,
                tick,
            });
        }
    }
}

fn interpolate(from: Vec2, to: Vec2, phase: f32) -> Vec2 {
    let blend = |a: i32, b: i32| a + ((b - a) as f32 * phase).round() as i32;
    Vec2::new(blend(from.x, to.x), blend(from.y, to.y))
}

#[derive(Default)]
pub struct BattleView {
    movement: BTreeMap<EntityId, Track>,
    phase: f32,
    effects: Vec<HitEffect>,
}

impl BattleView {
    pub fn for_world(world: &World, viewer: FactionId) -> Self {
        let mut view = Self::default();
        view.advance(world, viewer, TickReport::default());
        view
    }

    pub fn motion(&self, id: EntityId) -> Motion {
        self.movement
            .get(&id)
            .map(|entry| entry.motion)
            .unwrap_or_default()
    }

    pub fn interpolate(&mut self, fraction: f32) {
        self.phase = self.phase.max(fraction).min(1.);
    }

    pub fn phase(&self) -> f32 {
        self.phase
    }

    pub fn position(&self, unit: &rise_core::sim::Unit) -> Vec2 {
        let Some(track) = self.movement.get(&unit.id) else {
            return unit.pos;
        };
        if track.to != unit.pos {
            return unit.pos;
        }
        interpolate(track.from, track.to, self.phase)
    }

    pub fn feet(&self, unit: &rise_core::sim::Unit) -> Vec2 {
        let Some(track) = self.movement.get(&unit.id).filter(|t| t.to == unit.pos) else {
            return unit.pos;
        };
        track.stance.feet(self.position(unit), self.phase)
    }

    pub fn actor(&self, world: &World, unit: &rise_core::sim::Unit) -> crate::art::Sprite {
        let base = crate::art::Sprite::actor(world, unit);
        let Some(track) = self.movement.get(&unit.id) else {
            return base;
        };
        if track.to != unit.pos {
            return base;
        }
        if track.motion.stride == Stride::Still {
            return track.labor.map_or(base, |job| {
                base.working(job, world.tick.0.wrapping_add(u64::from(unit.id.0) * 7))
            });
        }
        let offset = (unit.id.0 % 19) as f32 * 0.38;
        base.walking(offset + track.traveled + track.step * self.phase)
    }

    pub fn prints(&self, id: EntityId, tick: Tick) -> impl Iterator<Item = Footprint> + '_ {
        self.movement
            .get(&id)
            .into_iter()
            .flat_map(|track| &track.prints)
            .filter_map(move |step| {
                let age = tick.0.checked_sub(step.tick.0)?;
                let progress = (age as f32 + self.phase) / TRAIL_TICKS as f32;
                (progress < 1.).then_some(Footprint {
                    ground: step.from,
                    heading: step.to,
                    progress,
                })
            })
    }

    pub fn impulse(&self, id: EntityId, tick: Tick, cam: &IsoCamera) -> (f32, f32) {
        let Some(hit) = self.movement.get(&id).and_then(|track| track.impulse) else {
            return (0., 0.);
        };
        let age = hit.elapsed(tick) as f32 + self.phase;
        if age >= 6. {
            return (0., 0.);
        }
        let pixels = match hit.trail {
            Trail::Contact => 5.,
            Trail::Arc => -1.6,
            Trail::Flash => -2.4,
            Trail::Heavy => -3.5,
        };
        let path = hit.path(cam);
        let (dx, dy) = (path.end.0 - path.start.0, path.end.1 - path.start.1);
        let strength =
            pixels * cam.zoom * (age * std::f32::consts::PI / 6.).sin() / dx.hypot(dy).max(1.);
        (dx * strength, dy * strength)
    }

    pub fn effects(&self) -> &[HitEffect] {
        &self.effects
    }

    pub fn damage_numbers(
        &self,
        cam: &IsoCamera,
        tick: Tick,
        selected: &[EntityId],
    ) -> Vec<DamageNumber> {
        let mut numbers = BTreeMap::new();
        for hit in &self.effects {
            if !selected.contains(&hit.target.id)
                && !hit.origin.is_some_and(|a| selected.contains(&a.id))
            {
                continue;
            }
            let Some(since) = hit.elapsed(tick).checked_sub(hit.travel_ticks) else {
                continue;
            };
            let life = since as f32 / (hit.lifetime() - hit.travel_ticks) as f32;
            let entry = numbers.entry(hit.target.id).or_insert(DamageNumber {
                damage: 0,
                life,
                position: hit.path(cam).end,
            });
            entry.damage += hit.damage;
            if life < entry.life {
                entry.life = life;
                entry.position = hit.path(cam).end;
            }
        }
        let mut placed: Vec<DamageNumber> = Vec::with_capacity(numbers.len());
        let height = DamageNumber::text_height(cam.zoom);
        for mut number in numbers.into_values() {
            let (x, y) = &mut number.position;
            *y -= cam.zoom * (10. + number.life * 18.);
            while placed.iter().any(|n| {
                (*x - n.position.0).abs() < height * 2.6 && (*y - n.position.1).abs() < height + 2.
            }) {
                *y -= height + 3.;
            }
            placed.push(number);
        }
        placed
    }

    pub fn advance(&mut self, world: &World, viewer: FactionId, report: TickReport) {
        let visible = |owner, pos: Vec2| {
            let (x, y) = pos.to_tile();
            owner == viewer || world.visibility_at(viewer, x, y) == Visibility::Visible
        };
        self.phase = 0.;
        self.movement
            .retain(|id, _| world.units.get(id).is_some_and(|u| visible(u.owner, u.pos)));
        let mut workplaces = Workplaces::default();
        for unit in world.units.values().filter(|u| visible(u.owner, u.pos)) {
            let labor = world
                .labor_at_site(unit)
                .filter(|(_, site)| visible(unit.owner, *site));
            let offset = workplaces.offset(unit, labor);
            let track = self
                .movement
                .entry(unit.id)
                .or_insert_with(|| Track::stationary(unit.pos, offset));
            track.arrive(unit.pos, offset, world.tick);
            track.labor = None;
            if track.motion.stride == Stride::Still
                && let Some((job, site)) = labor
            {
                if matches!(job, Labor::Build | Labor::Repair) {
                    track.motion.turn(unit.pos, site);
                }
                track.labor = Some(job);
            }
        }
        self.effects
            .retain(|e| e.elapsed(world.tick) < e.lifetime());
        for strike in report.strikes {
            let source = strike.attacker;
            let target = strike.target;
            if !visible(target.owner, target.pos) {
                continue;
            }
            let origin = visible(source.owner, source.pos).then_some(source);
            let effect = HitEffect::new(world, strike, origin);
            if let Some(attacker) = origin
                && let Some(track) = self.movement.get_mut(&attacker.id)
            {
                track.motion.turn(attacker.pos, target.pos);
                track.impulse = Some(effect);
            }
            self.effects.push(effect);
        }
    }
}

impl DamageNumber {
    pub fn text_height(zoom: f32) -> f32 {
        (5.4 * zoom).clamp(11., 16.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trail {
    Contact,
    Arc,
    Flash,
    Heavy,
}

#[derive(Clone, Copy, Debug)]
pub struct HitEffect {
    pub launched: Tick,
    pub origin: Option<Combatant>,
    pub target: Combatant,
    pub damage: i32,
    pub impact: Impact,
    pub trail: Trail,
    pub travel_ticks: u64,
}

impl HitEffect {
    fn new(world: &World, strike: Strike, origin: Option<Combatant>) -> Self {
        let target = strike.target;
        let mut trail = Trail::Contact;
        let mut travel_ticks = 0;
        if let Some(attacker) = origin {
            let distance = attacker.pos.distance(target.pos);
            let age = world.factions[&attacker.owner].age;
            trail = if matches!(attacker.kind, Subject::Unit(UnitKind::Siege)) {
                Trail::Heavy
            } else if distance <= FIXED_SCALE * 3 / 2 && age < Age::Gunpowder {
                Trail::Contact
            } else if age >= Age::Gunpowder {
                Trail::Flash
            } else {
                Trail::Arc
            };
            travel_ticks = match trail {
                Trail::Contact => 0,
                Trail::Flash => 2,
                Trail::Arc | Trail::Heavy => (distance / FIXED_SCALE + 2).clamp(2, 8) as u64,
            };
        }
        Self {
            launched: world.tick,
            origin,
            target,
            damage: strike.damage,
            impact: strike.impact,
            trail,
            travel_ticks,
        }
    }

    pub fn lifetime(&self) -> u64 {
        self.travel_ticks + if self.impact == Impact::Hit { 13 } else { 24 }
    }

    pub fn elapsed(&self, now: Tick) -> u64 {
        now.0.saturating_sub(self.launched.0)
    }

    pub fn path(&self, cam: &IsoCamera) -> Flight {
        let point = |actor: Combatant| {
            let (x, y) = cam.world_to_screen(actor.pos);
            let height = match actor.kind {
                Subject::Unit(kind) => crate::art::Sprite::unit_size(kind) * 0.37,
                Subject::Building(kind) => crate::art::Sprite::dimensions(kind).1 * 0.32,
            };
            (x, y - height * cam.zoom)
        };
        let end = point(self.target);
        let start = self.origin.map_or(end, point);
        let peak = match self.trail {
            Trail::Arc => 3.8,
            Trail::Heavy => 6.5,
            Trail::Contact | Trail::Flash => 0.,
        } * self.travel_ticks as f32
            * cam.zoom;
        Flight { start, end, peak }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub start: (f32, f32),
    pub end: (f32, f32),
    peak: f32,
}

impl Flight {
    pub fn position(&self, fraction: f32) -> (f32, f32) {
        let time = fraction.clamp(0., 1.);
        let (x, y) = self.start;
        let rise = 4. * time * (1. - time) * self.peak;
        (
            x + (self.end.0 - x) * time,
            y + (self.end.1 - y) * time - rise,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: FactionId = FactionId(0);
    const AWAY: FactionId = FactionId(1);

    fn incident(from: Vec2, to: Vec2) -> Strike {
        let attacker = Combatant {
            id: EntityId(90),
            owner: AWAY,
            pos: from,
            kind: Subject::Unit(UnitKind::Slinger),
        };
        let target = Combatant {
            id: EntityId(91),
            owner: HOME,
            pos: to,
            kind: Subject::Unit(UnitKind::Scout),
        };
        Strike {
            attacker,
            target,
            damage: 6,
            impact: Impact::Hit,
        }
    }

    #[test]
    fn projectiles_do_not_give_away_hidden_positions() {
        let world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let shown = Vec2::from_tile(8, 8);
        let hidden = Vec2::from_tile(30, 30);
        let mut unseen = incident(shown, hidden);
        unseen.target.owner = AWAY;
        unseen.attacker.owner = HOME;
        let report = TickReport {
            events: Vec::new(),
            strikes: vec![unseen, incident(hidden, shown)],
        };
        view.advance(&world, HOME, report);
        assert_eq!(view.effects().len(), 1);
        let effect = view.effects()[0];
        assert_eq!(effect.origin, None);
        assert_eq!(effect.travel_ticks, 0);
        assert_eq!(effect.trail, Trail::Contact);
        let mut camera = IsoCamera::new(480., 320.);
        camera.focus_world(hidden);
        assert_eq!(view.soundscape(&world, HOME, &camera).impact, None);
        camera.focus_world(shown);
        let sound = view.soundscape(&world, HOME, &camera).impact.unwrap();
        assert_eq!((sound.pan, sound.trail), (0, Trail::Contact));
    }

    #[test]
    fn terrain_audio_cannot_reveal_uncharted_land_or_continue_on_the_map() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let view = BattleView::for_world(&world, HOME);
        let mut camera = IsoCamera::new(120., 60.);
        camera.focus_tile(8, 8);
        world.map.tiles.fill(rise_core::Terrain::Forest);
        let forest = view.soundscape(&world, HOME, &camera);
        assert_eq!((forest.forest, forest.water), (100, 0));
        camera.map = crate::MapMode::Territory;
        assert_eq!(
            view.soundscape(&world, HOME, &camera),
            Soundscape::default()
        );
        camera.map = crate::MapMode::Inset;
        camera.focus_tile(30, 30);
        assert_eq!(
            view.soundscape(&world, HOME, &camera),
            Soundscape::default()
        );
        world.map.tiles.fill(rise_core::Terrain::Water);
        assert_eq!(
            view.soundscape(&world, HOME, &camera),
            Soundscape::default()
        );
        camera.focus_tile(8, 8);
        assert_eq!(view.soundscape(&world, HOME, &camera).water, 100);
    }

    #[test]
    fn impact_sound_tracks_the_landing_point_and_expires_before_the_sparks() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let hit = incident(Vec2::from_tile(11, 7), Vec2::from_tile(8, 10));
        view.advance(
            &world,
            HOME,
            TickReport {
                events: vec![],
                strikes: vec![hit],
            },
        );
        let mut camera = IsoCamera::new(800., 460.);
        assert!(view.soundscape(&world, HOME, &camera).impact.is_none());
        world.tick.0 += view.effects()[0].travel_ticks;
        let left = view.soundscape(&world, HOME, &camera).impact.unwrap();
        assert_eq!(left.time, world.tick);
        assert!(left.pan < 0);
        camera.focus_tile(5, 11);
        let right = view.soundscape(&world, HOME, &camera).impact.unwrap();
        assert!(right.pan > 0);
        assert_eq!(left.time, right.time);
        world.tick.0 += 10;
        view.advance(&world, HOME, TickReport::default());
        assert!(!view.effects().is_empty());
        assert!(view.soundscape(&world, HOME, &camera).impact.is_none());
    }

    #[test]
    fn arcing_flight_meets_both_ends_at_every_zoom_and_expires_while_offscreen() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let report = TickReport {
            events: Vec::new(),
            strikes: vec![incident(Vec2::from_tile(11, 7), Vec2::from_tile(8, 10))],
        };
        view.advance(&world, HOME, report);
        let effect = view.effects()[0];
        assert_eq!(effect.trail, Trail::Arc);
        let mut cam = IsoCamera::new(1024., 768.);
        for zoom in [0.5, 1., 2.5] {
            cam.zoom = zoom;
            let path = effect.path(&cam);
            assert_eq!(path.position(0.), path.start);
            let end = path.position(1.);
            assert!((end.0 - path.end.0).abs() < 0.001 && (end.1 - path.end.1).abs() < 0.001);
            assert!(path.position(0.5).1 < path.start.1.min(path.end.1));
        }
        world.tick = Tick(effect.lifetime());
        view.advance(&world, HOME, TickReport::default());
        assert!(view.effects().is_empty());
    }

    #[test]
    fn only_selected_fights_have_readouts_and_simultaneous_hits_share_a_number() {
        let world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let p = Vec2::from_tile(8, 8);
        let hit = incident(p, p);
        let mut neighbor = hit;
        neighbor.target.id = EntityId(123);
        view.advance(
            &world,
            HOME,
            TickReport {
                events: Vec::new(),
                strikes: vec![hit, neighbor, hit],
            },
        );
        let cam = IsoCamera::new(1024., 768.);
        assert!(view.damage_numbers(&cam, world.tick, &[]).is_empty());
        let numbers = view.damage_numbers(&cam, world.tick, &[hit.attacker.id]);
        assert_eq!(numbers.len(), 2);
        assert_eq!(numbers[0].damage, hit.damage * 2);
        assert_ne!(numbers[0].position, numbers[1].position);
    }

    #[test]
    fn trails_fade_on_the_ground_and_disappear_when_scouts_leave_sight() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let id = world.units.values().find(|u| u.owner == AWAY).unwrap().id;
        let mut view = BattleView::default();
        let shown = Vec2::from_tile(8, 8);
        let hidden = Vec2::from_tile(30, 30);
        let stride = Vec2::new(shown.x + FIXED_SCALE / 2, shown.y);
        for (tick, point, count) in [
            (0, shown, 0),
            (1, stride, 1),
            (10, stride, 1),
            (30, stride, 0),
            (31, shown, 1),
            (32, hidden, 0),
            (33, shown, 0),
        ] {
            world.units.get_mut(&id).unwrap().pos = point;
            world.tick = Tick(tick);
            view.advance(&world, HOME, TickReport::default());
            let prints: Vec<_> = view.prints(id, world.tick).collect();
            assert_eq!(prints.len(), count);
            if tick == 10 {
                assert_eq!((prints[0].ground, prints[0].heading), (shown, stride));
                assert!(prints[0].progress > 0.);
            }
        }
    }

    #[test]
    fn a_melee_strike_steps_into_contact_then_returns_to_rest() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let unit = world.units.values().find(|u| u.owner == AWAY).unwrap().id;
        let shown = Vec2::from_tile(8, 8);
        world.units.get_mut(&unit).unwrap().pos = shown;
        let mut hit = incident(shown, Vec2::from_tile(9, 8));
        hit.attacker.id = unit;
        view.advance(
            &world,
            HOME,
            TickReport {
                events: Vec::new(),
                strikes: vec![hit],
            },
        );
        let cam = IsoCamera::new(1024., 768.);
        assert_eq!(view.impulse(unit, Tick(0), &cam), (0., 0.));
        assert!(view.impulse(unit, Tick(3), &cam).0 > 0.);
        assert_eq!(view.impulse(unit, Tick(6), &cam), (0., 0.));
    }

    #[test]
    fn visual_motion_interpolates_visible_positions_without_extrapolating_or_rewinding() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let unit = world.units.values().find(|u| u.owner == HOME).unwrap();
        let (id, start) = (unit.id, unit.pos);
        view.advance(&world, HOME, TickReport::default());
        world.units.get_mut(&id).unwrap().pos.x += 200;
        let checksum = world.checksum();
        view.advance(&world, HOME, TickReport::default());
        for (phase, x) in [(0., 0), (0.25, 50), (0.5, 100), (0., 100), (1.25, 200)] {
            view.interpolate(phase);
            assert_eq!(view.position(&world.units[&id]).x, start.x + x);
        }
        assert_eq!(checksum, world.checksum());
        world.units.get_mut(&id).unwrap().pos = Vec2::from_tile(30, 30);
        view.advance(&world, HOME, TickReport::default());
        assert_eq!(view.position(&world.units[&id]), Vec2::from_tile(30, 30));
    }

    #[test]
    fn travel_drives_pose_and_restores_the_stationary_sprite_after_stopping() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let id = world
            .units
            .values()
            .find(|u| u.owner == HOME && u.kind == UnitKind::Citizen)
            .unwrap()
            .id;
        world.units.get_mut(&id).unwrap().order = rise_core::Order::Idle;
        let look = |view: &BattleView, w: &World| view.actor(w, &w.units[&id]);
        let base = look(&view, &world);
        view.advance(&world, HOME, TickReport::default());
        let mut sprites = std::collections::BTreeSet::new();
        for _ in 0..5 {
            world.units.get_mut(&id).unwrap().pos.x += FIXED_SCALE / 4;
            view.advance(&world, HOME, TickReport::default());
            for phase in [0., 0.5, 1.] {
                view.interpolate(phase);
                let pose = look(&view, &world);
                assert_ne!(pose, base);
                sprites.insert(pose);
                view.interpolate(phase);
                assert_eq!(look(&view, &world), pose);
            }
        }
        assert_eq!(sprites.len(), 4);
        view.advance(&world, HOME, TickReport::default());
        assert_eq!(look(&view, &world), base);
    }

    #[test]
    fn harvest_uses_four_age_specific_poses_and_clears_when_stopped() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let site = world
            .buildings
            .values()
            .find(|b| b.owner == HOME && b.kind == rise_core::BuildingKind::Farm)
            .unwrap();
        let (site_id, center) = (site.id, site.center());
        let worker = world
            .units
            .values_mut()
            .find(|u| u.order == rise_core::Order::Work(site_id))
            .unwrap();
        worker.pos = center;
        let id = worker.id;
        let mut view = BattleView::default();
        let mut poses = std::collections::BTreeSet::new();
        for (i, age) in [Age::Ancient, Age::Industrial, Age::Modern]
            .into_iter()
            .enumerate()
        {
            world.factions.get_mut(&HOME).unwrap().age = age;
            for tick in 0..24 {
                world.tick = Tick(tick);
                view.advance(&world, HOME, TickReport::default());
                poses.insert(view.actor(&world, &world.units[&id]));
            }
            assert_eq!(poses.len(), (i + 1) * 4);
        }
        world.units.get_mut(&id).unwrap().order = rise_core::Order::Idle;
        view.advance(&world, HOME, TickReport::default());
        let unit = &world.units[&id];
        assert_eq!(
            view.actor(&world, unit),
            crate::art::Sprite::actor(&world, unit)
        );
    }

    #[test]
    fn builders_facing_each_other_on_opposite_sides_of_a_new_site() {
        use rise_core::{BuildingKind, Command};
        let mut world = World::new_skirmish(7, &["Rome", "Shore"]);
        world.factions.get_mut(&HOME).unwrap().tech.commerce = 1;
        let tile = (11, 9);
        let mut workers = world
            .units
            .values_mut()
            .filter(|u| u.owner == HOME && u.kind == UnitKind::Citizen);
        let mut station = |x| {
            let u = workers.next().unwrap();
            u.pos = Vec2::from_tile(x, tile.1);
            u.id
        };
        let (west, east) = (station(10), station(12));
        world.apply_command(
            HOME,
            &Command::Construct {
                builder: west,
                kind: BuildingKind::Market,
                tile,
            },
        );
        world.apply_command(HOME, &Command::assist(east, tile));
        let view = BattleView::for_world(&world, HOME);
        assert_eq!(view.motion(west).facing, Facing::Right);
        assert_eq!(view.motion(east).facing, Facing::Left);
    }

    #[test]
    fn standing_still_keeps_the_last_visible_direction() {
        let mut world = World::new_skirmish(9, &["Home", "West"]);
        let mut view = BattleView::default();
        let id = world.units.values().find(|u| u.owner == HOME).unwrap().id;
        view.advance(&world, HOME, TickReport::default());
        world.units.get_mut(&id).unwrap().pos.y += FIXED_SCALE;
        view.advance(&world, HOME, TickReport::default());
        assert_eq!(
            view.motion(id),
            Motion {
                facing: Facing::Left,
                stride: Stride::Walking
            }
        );
        view.advance(&world, HOME, TickReport::default());
        assert_eq!(
            view.motion(id),
            Motion {
                facing: Facing::Left,
                stride: Stride::Still
            }
        );
    }
}
