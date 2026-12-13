use crate::{IsoCamera, art::Sprite, scene::FlightPreview};
use rise_core::{
    FIXED_SCALE, FactionId, TICKS_PER_SECOND, TechTrack, Tick, Vec2, Visibility, World,
    sim::{AirService, Flight, FlightOffer, FlightPhase, FlightPlan, SUPPLY_RANGE, SURVEY_RADIUS},
};
use std::f32::consts::PI;

type Point = (f32, f32);

#[derive(Default)]
pub struct Airspace {
    pub aircraft: Vec<Aircraft>,
    pub drops: Vec<SupplyDrop>,
}

pub struct Aircraft {
    pub owner: FactionId,
    pub sprite: Sprite,
    pub position: Vec2,
    pub ground: Point,
    pub altitude: f32,
    pub heading: f32,
    pub bank: f32,
    pub size: f32,
}

pub struct SupplyDrop {
    pub position: Vec2,
    pub remaining: u32,
    pub descent: f32,
    pub owner: FactionId,
}

pub struct Guidance {
    pub offer: FlightOffer,
    pub service: AirService,
    pub destination: Option<Destination>,
    pub landings: Vec<Vec2>,
}

pub struct Destination {
    pub position: Vec2,
    pub radius: i32,
    pub valid: bool,
}

impl FlightPreview {
    pub fn guidance(self, world: &World, viewer: FactionId) -> Option<Guidance> {
        let offer = world
            .flight_offer(viewer, self.airfield, self.service)
            .ok()?;
        let destination = self
            .target
            .filter(|&(x, y)| world.map.in_bounds(x, y))
            .map(|tile| {
                let route = world.flight_route(
                    viewer,
                    FlightPlan {
                        airfield: self.airfield,
                        service: self.service,
                        tile,
                    },
                );
                Destination {
                    position: route
                        .map_or_else(|_| Vec2::from_tile(tile.0, tile.1), |r| r.destination),
                    radius: match self.service {
                        AirService::Survey => SURVEY_RADIUS * FIXED_SCALE,
                        AirService::Relief => SUPPLY_RANGE,
                        AirService::Airlift => FIXED_SCALE,
                    },
                    valid: route.is_ok(),
                }
            });
        let landings = if self.service == AirService::Airlift {
            world
                .landing_sites(viewer)
                .map(|site| site.center())
                .filter(|p| offer.origin.within(*p, offer.range))
                .collect()
        } else {
            Vec::new()
        };
        Some(Guidance {
            landings,
            offer,
            service: self.service,
            destination,
        })
    }
}

impl Airspace {
    pub(crate) fn project(world: &World, viewer: FactionId, cam: &IsoCamera, phase: f32) -> Self {
        let mut sky = Self::default();
        for (_, flight) in world.flights() {
            let owner = flight.owner();
            let visible = |point: Vec2| {
                let (x, y) = point.to_tile();
                world.allied(viewer, owner)
                    || world.visibility_at(viewer, x, y) == Visibility::Visible
            };
            let remaining = flight.relief_ticks(world.tick);
            if remaining > 0 && visible(flight.destination()) {
                let elapsed = AirService::Relief.active_seconds() * TICKS_PER_SECOND - remaining;
                let descent =
                    (1.0 - (elapsed as f32 + phase) / (TICKS_PER_SECOND as f32 * 1.45)).max(0.);
                sky.drops.push(SupplyDrop {
                    owner,
                    position: flight.destination(),
                    remaining,
                    descent,
                });
            }
            if let Some(pos) = flight.position(world.tick).filter(|&p| visible(p)) {
                let aircraft = aircraft(world, flight, pos, phase, cam);
                if visible(aircraft.position) {
                    sky.aircraft.push(aircraft);
                }
            }
        }
        sky
    }
}

impl Aircraft {
    pub const FORESHORTENING: f32 = 0.68;
}

fn aircraft(world: &World, flight: &Flight, pos: Vec2, phase: f32, cam: &IsoCamera) -> Aircraft {
    let owner = flight.owner();
    let state = &world.factions[&owner];
    let sprite = Sprite::aircraft(
        flight.service(),
        state.age,
        state.tech.level(TechTrack::Science),
    );
    let flight_path = FlightPath::new(flight);
    let t = flight.phase_ticks(world.tick) as f32 + 1. - phase;
    let leg = flight.phase(world.tick);
    let track = flight_path.motion(flight, leg, t);
    let position = track
        .position
        .unwrap_or_else(|| interpolate(flight, world.tick, pos, phase));
    let ground = cam.world_to_screen(position);
    let (dx, dy) = track.direction;
    let (hw, hh) = cam.tile_half_size();
    let heading = ((dx - dy) * hw).atan2(-(dx + dy) * hh / Aircraft::FORESHORTENING);
    let lift = track.height;
    let width = if flight.service() == AirService::Survey {
        52.
    } else {
        66.
    };
    Aircraft {
        owner,
        position,
        ground,
        heading,
        bank: track.bank,
        sprite,
        altitude: cam.zoom * (6. + lift * 64.),
        size: cam.zoom * width * (0.74 + lift * 0.26),
    }
}

fn interpolate(flight: &Flight, now: Tick, pos: Vec2, phase: f32) -> Vec2 {
    let start = flight
        .position(Tick(now.0.saturating_sub(1)))
        .unwrap_or(pos);
    let blend = |a, b| a + ((b - a) as f32 * phase).round() as i32;
    Vec2::new(blend(start.x, pos.x), blend(start.y, pos.y))
}

struct FlightPath {
    forward: Point,
    target: Vec2,
    distance: f32,
}

struct Motion {
    position: Option<Vec2>,
    direction: Point,
    bank: f32,
    height: f32,
}

impl FlightPath {
    fn new(flight: &Flight) -> Self {
        let a = flight.origin();
        let b = flight.destination();
        let dx = (b.x - a.x) as f32;
        let dy = (b.y - a.y) as f32;
        let d = dx.hypot(dy);
        let forward = if d > 0. { (dx / d, dy / d) } else { (1., 0.) };
        Self {
            forward,
            target: b,
            distance: d,
        }
    }

    fn rotate(&self, along: f32, across: f32) -> Point {
        let (ux, uy) = self.forward;
        (along * ux - across * uy, along * uy + across * ux)
    }

    fn offset(&self, along: f32, across: f32) -> Vec2 {
        let (x, y) = self.rotate(along, across);
        Vec2::new(
            self.target.x + x.round() as i32,
            self.target.y + y.round() as i32,
        )
    }

    fn motion(&self, flight: &Flight, phase: FlightPhase, remaining: f32) -> Motion {
        let leg = flight.travel_ticks() as f32;
        let (home, sign) = match phase {
            FlightPhase::Surveying => return self.circle(remaining),
            FlightPhase::Outbound => (leg - remaining, 1.),
            FlightPhase::Returning => (remaining, -1.),
            FlightPhase::Refueling => (0., -1.),
        };
        let height = (home / (TICKS_PER_SECOND as f32 * 1.35)).clamp(0., 1.);
        let height = height * height * (3. - 2. * height);
        let turn_ticks = (TICKS_PER_SECOND as f32 * 0.75).min(leg * 0.4);
        let u = sign * (home - leg) / turn_ticks;
        if u.abs() < 1. && flight.service() != AirService::Survey {
            return self.turn(u, turn_ticks / leg, height);
        }
        Motion {
            position: None,
            direction: self.rotate(sign, 0.),
            bank: 0.,
            height,
        }
    }

    fn circle(&self, remaining: f32) -> Motion {
        let total = (AirService::Survey.active_seconds() * TICKS_PER_SECOND) as f32;
        let progress = PI * (1. - remaining / total).clamp(0., 1.);
        let (s, c) = (5. * progress).sin_cos();
        let radius = 2.8 * FIXED_SCALE as f32;
        Motion {
            position: Some(self.offset(radius * s, radius * (progress.cos() - c))),
            direction: self.rotate(c, s - 0.2 * progress.sin()),
            bank: 0.52 + 0.16 * c,
            height: 1. + s * 0.06,
        }
    }

    fn turn(&self, u: f32, fraction: f32, height: f32) -> Motion {
        let reach = self.distance * fraction;
        let q = u * u;
        let lateral = u * (1. - q).powi(2);
        Motion {
            position: Some(self.offset(-reach * q * (1.5 - 0.5 * q), reach * lateral)),
            direction: self.rotate(u * (2. * q - 3.), (1. - q) * (1. - 5. * q)),
            bank: 0.82 * (1. - q),
            height,
        }
    }
}
