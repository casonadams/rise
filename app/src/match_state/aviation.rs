use super::{CommandMode, Inspection, MatchState, Pointer};
use rise_core::{
    Command, EntityId, FIXED_SCALE, ManagementOrder, TICKS_PER_SECOND,
    sim::{
        AIRLIFT_CAPACITY, AirService, BOARDING_RADIUS, FlightBlock, FlightOffer, FlightPhase,
        FlightPlan, RELIEF_HEAL, SUPPLY_RANGE, SURVEY_RADIUS,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FlightBoard {
    offers: [Result<FlightOffer, FlightBlock>; AirService::ALL.len()],
    current: Option<(AirService, FlightPhase, u32)>,
    pub(crate) ready_in: u32,
}

impl FlightBoard {
    pub(crate) fn offer(&self, service: AirService) -> Result<FlightOffer, FlightBlock> {
        self.offers[service as usize]
    }

    pub(super) fn description(&self) -> String {
        if let Some((service, phase, seconds)) = self.current {
            let step = match phase {
                FlightPhase::Outbound => "in flight",
                FlightPhase::Returning => "returning",
                FlightPhase::Surveying => "on station",
                FlightPhase::Refueling => "refueling",
            };
            return format!(
                "{}  ·  {step}  {seconds}s  ·  Airfield ready in {}s",
                service.label(),
                self.ready_in
            );
        }
        let offer = match self.offer(AirService::Survey) {
            Ok(offer) => offer,
            Err(reason) => return problem(reason).into(),
        };
        let boarding = self.offer(AirService::Airlift).map_or(0, |o| o.reserves);
        format!(
            "Range  {} tiles   ·   {boarding}/{AIRLIFT_CAPACITY} ready to board   ·   Hold troops within {} tiles for airlift.",
            offer.range / FIXED_SCALE,
            BOARDING_RADIUS / FIXED_SCALE
        )
    }
}

pub(crate) fn problem(block: FlightBlock) -> &'static str {
    match block {
        FlightBlock::Unavailable => "Select a working Airfield.",
        FlightBlock::Disconnected => "Reclaim the city that supports this Airfield.",
        FlightBlock::Busy => "Wait for this Airfield to finish its flight and refuel.",
        FlightBlock::OutsideMap => "Choose a tile inside the map.",
        FlightBlock::OutOfRange => "Beyond flight range. Choose a closer tile.",
        FlightBlock::InsufficientResources => "Collect the resources to launch this flight.",
        FlightBlock::NeedLand => "Supplies need dry land.",
        FlightBlock::Unseen => "Scout the drop zone first.",
        FlightBlock::NoReserves => "Station troops next to this Airfield and order them to hold.",
        FlightBlock::NoLandingSite => "Choose a friendly fort or secure city.",
    }
}

pub(crate) fn prompt(service: AirService) -> &'static str {
    match service {
        AirService::Survey => {
            "Choose an area to survey, even in the fog. G opens the map. Esc cancels."
        }
        AirService::Relief => "Choose visible land for supplies. G opens the map. Esc cancels.",
        AirService::Airlift => {
            "Choose a friendly city or fort to receive reserves. G opens the map. Esc cancels."
        }
    }
}

pub(crate) fn details(service: AirService) -> String {
    let seconds = service.active_seconds();
    match service {
        AirService::Survey => {
            format!("Reveal a {SURVEY_RADIUS}-tile radius for {seconds}s, even in the fog.")
        }
        AirService::Relief => format!(
            "Supply allies within {} tiles and restore {RELIEF_HEAL} HP/s for {seconds}s.",
            SUPPLY_RANGE / FIXED_SCALE
        ),
        AirService::Airlift => format!(
            "Fly up to {AIRLIFT_CAPACITY} nearby idle or holding troops to a friendly city or fort."
        ),
    }
}

impl MatchState {
    pub(super) fn flight_board(&self, field: EntityId) -> FlightBoard {
        let world = &self.world;
        let flight = world.flight(field);
        let seconds = |ticks: u32| ticks.div_ceil(TICKS_PER_SECOND);
        FlightBoard {
            offers: AirService::ALL.map(|service| self.selected_offer(service)),
            current: flight.map(|f| {
                (
                    f.service(),
                    f.phase(world.tick),
                    seconds(f.phase_ticks(world.tick)),
                )
            }),
            ready_in: flight.map_or(0, |f| seconds(f.remaining(world.tick))),
        }
    }

    pub(super) fn selected_offer(&self, service: AirService) -> Result<FlightOffer, FlightBlock> {
        let field = self.selected_building().ok_or(FlightBlock::Unavailable)?.id;
        if self
            .pending_commands
            .iter()
            .any(|c| matches!(c,Command::Manage(ManagementOrder::Dispatch(p)) if p.airfield==field))
        {
            return Err(FlightBlock::Busy);
        }
        self.world.flight_offer(self.local_faction, field, service)
    }

    pub(crate) fn prepare_flight(&mut self, service: AirService) {
        if self.selected_offer(service).is_ok_and(|o| {
            self.world.factions[&self.local_faction]
                .resources
                .can_afford(o.price)
        }) {
            self.command_mode = CommandMode::Flight(service);
        }
    }

    fn flight_target(&self) -> Option<(i32, i32)> {
        let (x, y) = self.cursor_point()?;
        self.minimap_tile(x, y).or_else(|| self.hover_tile())
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn flight_preview(&self) -> Option<rise_render::scene::FlightPreview> {
        let CommandMode::Flight(service) = self.command_mode else {
            return None;
        };
        Some(rise_render::scene::FlightPreview {
            airfield: self.selected_building()?.id,
            service,
            target: self.flight_target(),
        })
    }

    pub(super) fn inspect_flight(&self, service: AirService) -> Option<Inspection> {
        let tile = self.flight_target()?;
        let plan = FlightPlan {
            airfield: self.selected_building()?.id,
            service,
            tile,
        };
        let (detail, hint, pointer) = match self.world.flight_route(self.local_faction, plan) {
            Ok(route) => {
                let seconds = route.travel_ticks.div_ceil(TICKS_PER_SECOND);
                let distance = route.origin.distance(route.destination) / FIXED_SCALE;
                (
                    format!("{distance} tiles  ·  Arrival in {seconds}s"),
                    details(service),
                    Pointer::Target,
                )
            }
            Err(reason) => (
                problem(reason).into(),
                "Choose a different destination".into(),
                Pointer::Blocked,
            ),
        };
        Some(Inspection {
            title: format!("{}  ·  {}, {}", service.label(), tile.0, tile.1),
            detail,
            hint,
            pointer,
        })
    }

    pub(super) fn launch(&mut self, service: AirService, tile: (i32, i32)) {
        let Some(field) = self.selected_building() else {
            return;
        };
        let plan = FlightPlan {
            airfield: field.id,
            service,
            tile,
        };
        if self.world.flight_route(self.local_faction, plan).is_ok() {
            self.pending_commands
                .push(Command::Manage(ManagementOrder::Dispatch(plan)));
            self.cancel_mode();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::{ClickKind, QuickSelect};
    use rise_core::{
        BuildingKind, FactionId, Nation, UnitKind, Vec2, World,
        sim::{Opening, Skirmish},
    };
    use rise_render::{FrameScene, MapMode};

    fn airbase() -> MatchState {
        let owner = FactionId(0);
        let mut w = World::new_game(
            17,
            &[("Home", Nation::Rome), ("West", Nation::China)],
            Skirmish {
                opening: Opening::Industrial,
                ..Default::default()
            },
        );
        w.factions.get_mut(&owner).unwrap().resources.oil = 150;
        let kind = BuildingKind::Airfield;
        let tile = (11, 8);
        let builder = w
            .units
            .values()
            .find(|u| w.can_start_construction(owner, u.id, kind, tile))
            .unwrap()
            .id;
        w.apply_command(
            owner,
            &Command::Construct {
                builder,
                kind,
                tile,
            },
        );
        for _ in 0..39 * TICKS_PER_SECOND {
            w.step(&[]);
        }
        let mut game = MatchState::from_world(w, owner, Vec::new());
        game.quick_select(QuickSelect::Building(kind));
        game
    }

    fn map_point(game: &MatchState, (tx, ty): (i32, i32)) -> (f32, f32) {
        let (x, y, size) = game.camera.minimap_bounds();
        (
            x + size * (tx as f32 + 0.5) / game.world.map.width as f32,
            y + size * (ty as f32 + 0.5) / game.world.map.height as f32,
        )
    }

    #[test]
    fn invalid_map_target_keeps_prompt_then_valid_survey_shows_only_through_vision() {
        let mut game = airbase();
        game.prepare_flight(AirService::Survey);
        game.show_map(MapMode::Territory);
        let (x, y) = map_point(&game, (39, 23));
        game.handle_hover(x, y);
        assert_eq!(game.hud().inspection.unwrap().pointer, Pointer::Blocked);
        game.handle_click(x, y, ClickKind::Select);
        assert!(game.camera.map.expanded());
        assert!(game.pending_commands.is_empty());
        let (x, y) = map_point(&game, (25, 12));
        game.handle_hover(x, y);
        let guide = game
            .flight_preview()
            .unwrap()
            .guidance(&game.world, game.local_faction)
            .unwrap();
        assert!(guide.destination.unwrap().valid);
        assert_eq!(game.hud().inspection.unwrap().pointer, Pointer::Target);
        game.handle_click(x, y, ClickKind::Select);
        assert!(!game.camera.map.expanded());
        assert_eq!(game.command_mode, CommandMode::Select);
        game.plan_solo();
        assert!(game.hud().selection.flights.unwrap().ready_in > 0);
        let view = |g: &MatchState, viewer| FrameScene::build(&g.world, viewer, &g.camera, &[]);
        assert_eq!(view(&game, game.local_faction).airspace.aircraft.len(), 1);
        let rival = FactionId(1);
        assert!(view(&game, rival).airspace.aircraft.is_empty());
        let ticks = game.world.flight(game.selected[0]).unwrap().travel_ticks();
        for _ in 0..ticks + TICKS_PER_SECOND {
            game.tick_solo();
        }
        let aircraft = view(&game, game.local_faction).airspace.aircraft.remove(0);
        assert!(aircraft.altitude > 0. && aircraft.heading.is_finite());
        assert_ne!(aircraft.position, Vec2::from_tile(25, 12));
        game.world
            .vision
            .get_mut(&rival)
            .unwrap()
            .reveal_circle(&game.world.map, 25, 12, 9);
        assert_eq!(view(&game, rival).airspace.aircraft.len(), 1);
    }

    #[test]
    fn airlift_group_can_be_recalled_again_after_landing() {
        let mut game = airbase();
        let field = game.selected[0];
        let unit = game
            .world
            .units
            .values_mut()
            .find(|u| u.owner == game.local_faction && u.kind == UnitKind::Scout)
            .unwrap();
        unit.kind = UnitKind::Slinger;
        let id = unit.id;
        game.quick_select(QuickSelect::Unit(UnitKind::Slinger));
        game.assign_group(4);
        game.quick_select(QuickSelect::Building(BuildingKind::Airfield));
        game.prepare_flight(AirService::Airlift);
        let (x, y) = game.camera.world_to_screen(Vec2::from_tile(8, 8));
        game.handle_click(x, y, ClickKind::Select);
        game.plan_solo();
        let flight = game.world.flight(field).unwrap();
        assert!(flight.carries(id));
        let ticks = flight.travel_ticks();
        game.recall_group(4);
        assert_eq!(game.selected, [field]);
        for _ in 0..ticks {
            game.tick_solo();
        }
        let alert = game
            .hud()
            .bulletins
            .into_iter()
            .find(|m| m.title.contains("deployed"))
            .unwrap();
        game.quick_select(QuickSelect::Entity(alert.target.unwrap()));
        assert_eq!(
            game.selected,
            [id],
            "airlift notice should select the landing party"
        );
        assert!(game.hud().bulletins.is_empty());
        game.quick_select(QuickSelect::Building(BuildingKind::Airfield));
        game.recall_group(4);
        assert_eq!(game.selected, [id]);
    }
}
