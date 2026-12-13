use crate::{FIXED_SCALE, FactionId, UnitKind, Vec2, Visibility, World};

struct Hazard {
    point: Vec2,
    reach: i32,
    damage: i32,
}

pub(super) struct Hazards(Vec<Hazard>);

impl Hazards {
    pub(super) fn workers(world: &World, owner: FactionId) -> Self {
        Self::known(world, owner, UnitKind::is_combatant)
    }

    pub(super) fn crossing(world: &World, owner: FactionId) -> Self {
        Self::known(world, owner, |kind| kind == UnitKind::Warship)
    }

    fn known(world: &World, owner: FactionId, include: fn(UnitKind) -> bool) -> Self {
        let units = world
            .units
            .values()
            .filter(|unit| include(unit.kind) && unit.hp > 0 && world.hostile(owner, unit.owner))
            .filter(|unit| {
                let (x, y) = unit.pos.to_tile();
                world.visibility_at(owner, x, y) == Visibility::Visible && !world.embarked(unit)
            })
            .map(|unit| {
                let spec = world.unit_spec(unit);
                Hazard {
                    point: unit.pos,
                    reach: spec.range + FIXED_SCALE,
                    damage: spec.attack,
                }
            });
        let posts = world
            .known_buildings(owner)
            .filter(|b| world.hostile(owner, b.owner) && b.hp != Some(0))
            .filter_map(|site| {
                let attack = site.kind.attack_spec()?;
                Some(Hazard {
                    point: site.center(),
                    reach: attack.range + FIXED_SCALE,
                    damage: attack.damage,
                })
            });
        Self(posts.chain(units).collect())
    }

    fn covering(&self, point: Vec2) -> impl Iterator<Item = &Hazard> {
        self.0
            .iter()
            .filter(move |h| point.within(h.point, h.reach))
    }

    pub(super) fn exposed(&self, point: Vec2) -> bool {
        self.covering(point).next().is_some()
    }

    pub(super) fn exposure(&self, start: Vec2, end: Vec2) -> i32 {
        if self.0.is_empty() {
            return 0;
        }
        let steps = start.distance(end) / FIXED_SCALE;
        (0..=steps)
            .map(|n| start.step_toward(end, n * FIXED_SCALE))
            .flat_map(|sample| self.covering(sample))
            .map(|h| h.damage)
            .sum()
    }
}
