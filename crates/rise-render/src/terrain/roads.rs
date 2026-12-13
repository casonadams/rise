use crate::IsoCamera;
use rise_core::{Age, BuildingKind, EntityId, FactionId, Vec2, World};

type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    Earth,
    Stone,
    Asphalt,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Connection {
    District(EntityId),
    Trade,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Road {
    connection: Connection,
    pub(crate) age: Age,
    pub(crate) start: Vec2,
    pub(crate) end: Vec2,
}

pub(crate) struct Bend {
    pub(crate) start: Point,
    pub(crate) end: Point,
    pub(crate) center: Point,
}

pub(super) struct Verge {
    start: Point,
    span: Point,
    radius: f32,
}

impl Verge {
    pub(super) fn allows(&self, (x, y): Point, size: f32) -> bool {
        let (dx, dy) = self.span;
        let (x, y) = (x - self.start.0, y - self.start.1);
        let t = ((x * dx + y * dy) / (dx * dx + dy * dy).max(0.01)).clamp(0., 1.);
        (x - t * dx).powi(2) + (y - t * dy).powi(2) > (size + self.radius).powi(2)
    }
}

pub(crate) struct Traveler {
    pub(crate) site: EntityId,
    pub(crate) point: Point,
    pub(crate) heading: Point,
    pub(crate) distance: f32,
}

impl Bend {
    pub(crate) fn sample(&self, t: f32) -> (Point, Point) {
        let lerp = |(x, y): Point, (a, b): Point| (x + (a - x) * t, y + (b - y) * t);
        let a = lerp(self.start, self.center);
        let b = lerp(self.center, self.end);
        (lerp(a, b), (b.0 - a.0, b.1 - a.1))
    }
}

impl Road {
    pub(super) fn network(world: &World, viewer: FactionId) -> Vec<Self> {
        let Some(faction) = world.factions.get(&viewer) else {
            return Vec::new();
        };
        let age = faction.age;
        let streets = world
            .buildings
            .values()
            .filter(|b| b.owner == viewer && b.kind != BuildingKind::City)
            .filter_map(|site| {
                let city = world.buildings.get(&site.district_center()?)?;
                (city.owner == viewer
                    && world.map.overland_connection(city.center(), site.center()))
                .then(|| Self {
                    connection: Connection::District(site.id),
                    age,
                    start: city.center(),
                    end: site.center(),
                })
            });
        let roads = world.trade_roads(viewer).flat_map(|road| {
            road.segments().map(|(start, end)| Self {
                connection: Connection::Trade,
                age,
                start,
                end,
            })
        });
        streets.chain(roads).collect()
    }

    pub(super) fn clearance(self, cam: &IsoCamera) -> Option<Verge> {
        if self.connection != Connection::Trade {
            return None;
        }
        let start = cam.world_to_screen(self.start);
        let end = cam.world_to_screen(self.end);
        Some(Verge {
            start,
            span: (end.0 - start.0, end.1 - start.1),
            radius: 4. * self.width_factor() * cam.zoom,
        })
    }

    pub(crate) const fn width_factor(self) -> f32 {
        match self.connection {
            Connection::District(_) => 1.,
            Connection::Trade => 1.33,
        }
    }

    pub(crate) const fn surface(self) -> Surface {
        match self.age {
            Age::Ancient | Age::Classical | Age::Medieval => match self.connection {
                Connection::District(_) => Surface::Earth,
                Connection::Trade => Surface::Stone,
            },
            Age::Gunpowder | Age::Enlightenment | Age::Industrial => Surface::Stone,
            Age::Modern | Age::Information => Surface::Asphalt,
        }
    }

    pub(super) fn crosses(self, (x, y): (i32, i32)) -> bool {
        let (a, b) = self.start.to_tile();
        let (c, d) = self.end.to_tile();
        let (dx, dy) = (c - a, d - b);
        let along = (x - a) * dx + (y - b) * dy;
        let length_sq = dx * dx + dy * dy;
        let offset = (x - a) * dy - (y - b) * dx;
        (0..=length_sq).contains(&along) && 2 * offset * offset <= length_sq
    }

    pub(crate) fn project(self, cam: &IsoCamera) -> Bend {
        let start = cam.world_to_screen(self.start);
        let end = cam.world_to_screen(self.end);
        let dx = end.0 - start.0;
        let dy = end.1 - start.1;
        let swing = match self.surface() {
            Surface::Earth => 0.115,
            Surface::Stone => 0.075,
            Surface::Asphalt => 0.045,
        };
        let bend = match self.connection {
            Connection::Trade => 0.,
            Connection::District(site) if site.0.is_multiple_of(2) => swing,
            Connection::District(_) => -swing,
        };
        let center = (
            (start.0 + end.0) * 0.5 - dy * bend,
            (start.1 + end.1) * 0.5 + dx * bend,
        );
        Bend { start, end, center }
    }

    pub(crate) fn duration(self) -> u64 {
        let pace = match self.surface() {
            Surface::Earth | Surface::Stone => 1.15,
            Surface::Asphalt => 2.9,
        };
        let ticks = self.length() / pace * rise_core::TICKS_PER_SECOND as f32;
        ticks.ceil().max(1.) as u64
    }

    fn length(self) -> f32 {
        self.start.distance(self.end) as f32 / rise_core::FIXED_SCALE as f32
    }

    pub(crate) fn traffic(self, cam: &IsoCamera, cycle: f32) -> Option<Traveler> {
        let Connection::District(site) = self.connection else {
            return None;
        };
        let offset = (site.0 % 31) as f32 * 0.618_034;
        let position = (cycle + offset).fract() * 3.;
        let (t, sign) = if position < 1. {
            (position, 1.)
        } else if (1.5..2.5).contains(&position) {
            (2.5 - position, -1.)
        } else {
            return None;
        };
        let (point, direction) = self.project(cam).sample(t);
        if !cam.contains(point.0, point.1, 16. * cam.zoom) {
            return None;
        }
        let heading = (direction.0 * sign, direction.1 * sign);
        Some(Traveler {
            site,
            point,
            heading,
            distance: self.length() * t,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_owners_terrain_shows_a_secure_road_aligned_with_the_caravan() {
        use rise_core::{TICKS_PER_SECOND, UnitKind, sim::RouteOrder};
        let mut world = World::new_skirmish(7, &["West", "East"]);
        let owner = FactionId(0);
        let rival = FactionId(1);
        let mut town = world
            .trade_terminals(owner, UnitKind::Caravan)
            .next()
            .unwrap()
            .clone();
        let origin = town.id;
        let destination = EntityId(903);
        town.id = destination;
        town.tile = (15, 5);
        world.buildings.insert(destination, town);
        let unit = world
            .units
            .values_mut()
            .find(|u| u.owner == owner && u.kind == UnitKind::Scout)
            .unwrap();
        unit.kind = UnitKind::Caravan;
        let plan = RouteOrder {
            origin,
            destination,
            carrier: unit.id,
        };
        world.apply_command(owner, &plan.command());
        let route = |w: &World, viewer| {
            Road::network(w, viewer)
                .into_iter()
                .find(|road| road.connection == Connection::Trade)
        };
        assert!(route(&world, owner).is_none());
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
        }
        let road = route(&world, owner).unwrap();
        assert_eq!(road.start, world.buildings[&origin].center());
        assert_eq!(road.end, world.buildings[&destination].center());
        assert_eq!(road.surface(), Surface::Stone);
        let street = Road::network(&world, owner)[0];
        assert!(road.width_factor() > street.width_factor());
        let cam = IsoCamera::new(800., 600.);
        let line = road.project(&cam);
        let middle = Vec2::new(
            (road.start.x + road.end.x) / 2,
            (road.start.y + road.end.y) / 2,
        );
        let (x, y) = line.sample(0.5).0;
        assert_eq!(cam.screen_to_world(x, y), middle);
        assert!(road.traffic(&cam, 0.2).is_none());
        assert!(route(&world, rival).is_none());
        world.buildings.get_mut(&destination).unwrap().hp = 0;
        assert!(route(&world, owner).is_none());
    }

    #[test]
    fn a_forested_pass_keeps_the_trade_road_clear_and_keeps_trees_beside_it() {
        use super::super::TerrainFrame;
        use rise_core::{Terrain, Visibility};
        let world = World::new_skirmish(7, &["West", "East"]);
        let cam = IsoCamera::new(960., 720.);
        let mut frame = TerrainFrame::capture(&world, FactionId(0), cam, (960, 720));
        frame.sight.fill(Visibility::Unexplored);
        frame.reserved.clear();
        frame.roads = vec![Road {
            connection: Connection::Trade,
            start: Vec2::from_tile(8, 8),
            end: Vec2::from_tile(16, 8),
            age: Age::Classical,
        }];
        for y in [8, 12] {
            let i = frame.map.index(12, y).unwrap();
            frame.map.tiles[i] = Terrain::Forest;
            frame.sight[i] = Visibility::Visible;
        }
        let trees = frame.scenery();
        assert_eq!(trees.len(), 1);
        let (x, y) = trees[0].base;
        assert_eq!(cam.screen_to_world(x, y).to_tile(), (12, 12));
    }

    #[test]
    fn traffic_follows_the_same_curve_both_ways_and_stops_at_each_end() {
        let mut cam = IsoCamera::new(600., 400.);
        cam.focus_tile(10, 8);
        let road = Road {
            connection: Connection::District(EntityId(0)),
            age: Age::Ancient,
            start: Vec2::from_tile(8, 8),
            end: Vec2::from_tile(12, 8),
        };
        let bend = road.project(&cam);
        assert_eq!(road.traffic(&cam, 0.).unwrap().point, bend.start);
        let out = road.traffic(&cam, 0.5 / 3.).unwrap();
        let back = road.traffic(&cam, 2. / 3.).unwrap();
        assert_eq!(out.site, EntityId(0));
        assert_eq!(out.point, back.point);
        assert_eq!(out.heading, (-back.heading.0, -back.heading.1));
        assert_eq!(out.distance, 2.);
        assert_eq!(back.distance, out.distance);
        assert!(road.traffic(&cam, 1.3 / 3.).is_none());
        assert!(road.traffic(&cam, 2.7 / 3.).is_none());
        assert_eq!(road.traffic(&cam, 0.5).unwrap().point, bend.end);
        assert_eq!(road.surface(), Surface::Earth);
        let tramway = Road {
            age: Age::Industrial,
            ..road
        };
        assert_eq!(tramway.surface(), Surface::Stone);
        let avenue = Road {
            age: Age::Information,
            ..road
        };
        assert_eq!(avenue.surface(), Surface::Asphalt);
        assert!(avenue.duration() < road.duration());
    }
}
