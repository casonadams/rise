use super::{IsoCamera, Sprite};
use rise_core::{BuildingKind, FactionId, Vec2, Visibility, World, sim::BuildingWork};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worksite {
    pub owner: FactionId,
    pub tile: (i32, i32),
    pub kind: BuildingKind,
    pub label: &'static str,
    pub sprite: Sprite,
    pub progress: f32,
    pub crew: Option<BuildingWork>,
}

impl Worksite {
    pub fn visible(world: &World, viewer: FactionId) -> impl Iterator<Item = Self> + '_ {
        world.factions.iter().flat_map(move |(&owner, nation)| {
            let local = owner == viewer;
            let seen =
                move |(x, y)| local || world.visibility_at(viewer, x, y) == Visibility::Visible;
            let commission = world
                .wonder_project(owner)
                .filter(|bid| seen(bid.tile))
                .map(|bid| Self {
                    owner,
                    tile: bid.tile,
                    kind: BuildingKind::Wonder,
                    label: bid.kind.spec().label,
                    sprite: Sprite::project(bid.percent),
                    progress: f32::from(bid.percent) / 100.,
                    crew: None,
                });
            let sites = world.building_work(owner).filter_map(move |work| {
                if !seen(work.tile) {
                    return None;
                }
                let (sprite, progress) =
                    Sprite::construction(work.kind, nation.age, work.solo_ticks)?;
                if !local && work.on_site == 0 && progress <= 0. {
                    return None;
                }
                Some(Self {
                    owner,
                    tile: work.tile,
                    kind: work.kind,
                    label: work.kind.spec().label,
                    sprite,
                    progress,
                    crew: local.then_some(work),
                })
            });
            commission.into_iter().chain(sites)
        })
    }

    pub fn center(self) -> Vec2 {
        Vec2::from_tile(self.tile.0, self.tile.1)
    }

    pub fn at(world: &World, viewer: FactionId, camera: &IsoCamera, pos: Vec2) -> Option<Self> {
        Self::visible(world, viewer)
            .filter(|site| camera.hits_structure(pos, site.center(), site.kind))
            .min_by_key(|site| pos.distance_sq(site.center()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{Age, Command, Resources, UnitKind, WonderKind};

    const BUILDER: FactionId = FactionId(0);
    const SCOUT: FactionId = FactionId(1);

    #[test]
    fn rivals_see_work_in_progress_but_no_travel_orders_or_staffing() {
        let mut w = World::new_skirmish(7, &["One", "Two"]);
        let tile = (11, 9);
        let kind = BuildingKind::Market;
        w.factions.get_mut(&BUILDER).unwrap().tech.commerce = 1;
        let worker = w
            .units
            .values_mut()
            .find(|u| u.owner == BUILDER && u.kind == UnitKind::Citizen)
            .unwrap();
        worker.pos = Vec2::from_tile(8, 8);
        let builder = worker.id;
        w.apply_command(
            BUILDER,
            &Command::Construct {
                builder,
                kind,
                tile,
            },
        );
        let visit = |world: &mut World| {
            world
                .vision
                .get_mut(&SCOUT)
                .unwrap()
                .reveal_circle(&world.map, tile.0, tile.1, 0);
            Worksite::visible(world, SCOUT).next()
        };
        assert!(visit(&mut w).is_none());
        let plan = Worksite::visible(&w, BUILDER).next().unwrap();
        assert_eq!(plan.crew.unwrap().builder, builder);
        assert_eq!(plan.progress, 0.);
        w.units.get_mut(&builder).unwrap().pos = plan.center();
        let duration = kind.construction_ticks().unwrap();
        for _ in 0..duration / 2 {
            w.step(&[]);
        }
        let seen = visit(&mut w).unwrap();
        assert_eq!(seen.kind, kind);
        assert_eq!(seen.tile, tile);
        assert_eq!(seen.crew, None);
        assert_ne!(seen.sprite, plan.sprite);
        assert!((seen.progress - 0.5).abs() < f32::EPSILON);
        w.vision.get_mut(&SCOUT).unwrap().decay_to_explored();
        assert!(Worksite::visible(&w, SCOUT).next().is_none());
        assert_eq!(
            Worksite::visible(&w, BUILDER)
                .next()
                .unwrap()
                .crew
                .unwrap()
                .on_site,
            1
        );
    }

    #[test]
    fn a_public_wonder_race_only_exposes_its_location_in_sight() {
        let mut w = World::new_skirmish(222, &["West", "East"]);
        let nation = w.factions.get_mut(&BUILDER).unwrap();
        nation.age = Age::Information;
        nation.resources = Resources::new(5000, 5000, 5000, 5000, 5000, 5000);
        let kind = WonderKind::MeridianClock;
        let tile = (0..w.map.width)
            .flat_map(|x| (0..w.map.height).map(move |y| (x, y)))
            .find(|&p| w.can_build_wonder(BUILDER, kind, p))
            .unwrap();
        w.apply_command(BUILDER, &Command::BuildWonder { kind, tile });
        for _ in 0..14 * rise_core::TICKS_PER_SECOND {
            w.step(&[]);
        }
        let home = Worksite::visible(&w, BUILDER).next().unwrap();
        assert_eq!(home.label, kind.spec().label);
        assert!(home.progress > 0.);
        assert!(Worksite::visible(&w, SCOUT).next().is_none());
        w.vision
            .get_mut(&SCOUT)
            .unwrap()
            .reveal_circle(&w.map, tile.0, tile.1, 0);
        assert_eq!(Worksite::visible(&w, SCOUT).next(), Some(home));
        w.vision.get_mut(&SCOUT).unwrap().decay_to_explored();
        assert!(Worksite::visible(&w, SCOUT).next().is_none());
    }
}
