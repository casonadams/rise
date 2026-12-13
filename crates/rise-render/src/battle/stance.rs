use super::{BTreeMap, EntityId, FIXED_SCALE, Labor, Vec2};
use rise_core::{Order, ResourceKind, sim::Unit};

// Offsets in hundredths of a tile follow the front edges of the camp sprite.
const LOG_STATIONS: &[(i32, i32)] = &[
    (84, 0),
    (0, 84),
    (68, 68),
    (82, -50),
    (-50, 82),
    (48, 0),
    (0, 48),
    (87, 42),
    (42, 87),
];

#[derive(Default)]
pub(super) struct Workplaces {
    loggers: BTreeMap<EntityId, usize>,
}

impl Workplaces {
    pub(super) fn offset(&mut self, unit: &Unit, labor: Option<(Labor, Vec2)>) -> Vec2 {
        let (Order::Work(id), Some((Labor::Harvest(resource), site))) = (unit.order, labor) else {
            return Vec2::ZERO;
        };
        let (x, y) = match resource {
            ResourceKind::Food => (25, 35),
            ResourceKind::Timber => {
                let slot = self.loggers.entry(id).or_default();
                let station = LOG_STATIONS.get(*slot).copied().unwrap_or_default();
                *slot += 1;
                station
            }
            ResourceKind::Metal
            | ResourceKind::Knowledge
            | ResourceKind::Oil
            | ResourceKind::Wealth => return Vec2::ZERO,
        };
        let goal = Vec2::new(
            site.x + x * FIXED_SCALE / 100,
            site.y + y * FIXED_SCALE / 100,
        );
        let feet = unit.pos.step_toward(goal, FIXED_SCALE);
        Vec2::new(feet.x - unit.pos.x, feet.y - unit.pos.y)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Stance {
    from: Vec2,
    to: Vec2,
}

impl Stance {
    pub(super) fn at(offset: Vec2) -> Self {
        Self {
            from: offset,
            to: offset,
        }
    }

    pub(super) fn approach(&mut self, offset: Vec2) {
        self.from = self.to;
        self.to = self.from.step_toward(offset, FIXED_SCALE / 6);
    }

    pub(super) fn feet(self, pos: Vec2, phase: f32) -> Vec2 {
        let offset = super::interpolate(self.from, self.to, phase);
        Vec2::new(pos.x + offset.x, pos.y + offset.y)
    }
}
