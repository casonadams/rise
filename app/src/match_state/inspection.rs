use super::{BuildChoice, CommandMode, MatchState, catalog};
use rise_core::{
    Building, BuildingKind, EntityId, FIXED_SCALE, RareKind, Vec2,
    sim::{PlacementBlock, Unit},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pointer {
    Select,
    Target,
    Build,
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inspection {
    pub(crate) title: String,
    pub(crate) detail: String,
    pub(crate) hint: String,
    pub(crate) pointer: Pointer,
}

#[derive(Clone, Copy)]
pub(super) enum MapCursor {
    Hidden,
    Screen(f32, f32),
    Suggested(BuildingKind, Vec2),
    NoSite(BuildingKind),
}

impl MatchState {
    pub(super) fn cursor_point(&self) -> Option<(f32, f32)> {
        match self.cursor {
            MapCursor::Screen(x, y) => Some((x, y)),
            MapCursor::Suggested(kind, pos)
                if self.command_mode == CommandMode::Place(BuildChoice::Building(kind)) =>
            {
                let (x, y) = self.camera.world_to_screen(pos);
                self.camera.contains(x, y, 0.).then_some((x, y))
            }
            MapCursor::Hidden | MapCursor::Suggested(..) | MapCursor::NoSite(_) => None,
        }
    }

    pub(super) fn inspect(&self) -> Option<Inspection> {
        if let MapCursor::NoSite(kind) = self.cursor
            && self.command_mode == CommandMode::Place(BuildChoice::Building(kind))
        {
            return Some(self.site_guidance(kind));
        }
        if let CommandMode::Flight(service) = self.command_mode {
            return self.inspect_flight(service);
        }
        if self.camera.map.expanded() {
            return self.map_inspection();
        }
        if let Some(hit) = self.site_label(self.cursor_point()?) {
            use rise_render::sites::LabelHit;
            return match hit {
                LabelHit::Select(id) => self.entity_inspection(id),
                LabelHit::Staff(id) => {
                    let mut info = self.entity_inspection(id)?;
                    info.hint = "Assign the nearest idle citizen".into();
                    info.pointer = Pointer::Select;
                    Some(info)
                }
            };
        }
        let pos = self.hovered_point()?;
        if self.command_mode == CommandMode::Rally {
            return self.rally_preview(pos);
        }
        if let CommandMode::Place(choice) = self.command_mode {
            return Some(self.site_inspection(choice, pos.to_tile()));
        }
        if let Some(site) = self.site_at(pos) {
            return Some(self.worksite_inspection(site));
        }
        if let Some(id) = self.pointed_entity(pos) {
            return self.entity_inspection(id);
        }
        if let Some(b) = self.remembered_at(pos) {
            return Some(Inspection {
                title: b.kind.spec().label.into(),
                detail: "Last seen here".into(),
                hint: "Scout to update this position".into(),
                pointer: Pointer::Target,
            });
        }
        self.landmark_inspection(pos)
            .or_else(|| self.resource_inspection(pos))
            .or_else(|| self.crossing_inspection(pos))
    }

    fn resource_inspection(&self, pos: Vec2) -> Option<Inspection> {
        if let Some(site) = self.rare_at(pos) {
            return Some(self.trade_inspection(site.kind));
        }
        if let Some(node) = self.deposit_at(pos) {
            return Some(Inspection {
                title: format!("{} deposit", node.kind.label()),
                detail: node
                    .remaining
                    .map_or_else(|| "Last seen here".into(), |n| format!("{n} remaining")),
                hint: if self.has_selected_citizen() {
                    "Right-click to gather"
                } else {
                    "Select a citizen to gather"
                }
                .into(),
                pointer: Pointer::Target,
            });
        }
        if let Some(point) = self
            .world
            .discovered_shoals(self.local_faction)
            .find(|&point| self.camera.hits_resource(pos, point))
        {
            return Some(self.shoal_inspection(point));
        }
        let oil = self
            .world
            .discovered_oil(self.local_faction)
            .any(|(x, y)| self.camera.hits_resource(pos, Vec2::from_tile(x, y)));
        oil.then(|| Inspection {
            title: "Oil field".into(),
            detail: "Build an Oil Well in your territory".into(),
            hint: requirement(BuildingKind::OilWell),
            pointer: Pointer::Target,
        })
    }

    fn crossing_inspection(&self, pos: Vec2) -> Option<Inspection> {
        let (x, y) = pos.to_tile();
        if self.world.settings().landscape != rise_core::sim::Landscape::Archipelago
            || !self.world.map.navigable(x, y)
            || !self
                .selected
                .iter()
                .filter_map(|id| self.world.units.get(id))
                .any(|u| !u.kind.is_vessel())
        {
            return None;
        }
        Some(Inspection {
            title: "Sea crossing".into(),
            detail: "Units board ferries automatically".into(),
            hint: "Order a move to land on the far shore".into(),
            pointer: Pointer::Target,
        })
    }

    fn shoal_inspection(&self, point: Vec2) -> Inspection {
        let boat = self.world.fishing_boat_at(self.local_faction, point);
        let hint = match boat {
            Some(unit) if unit.pos == point => "Your fishing boat is working here",
            Some(_) => "Your fishing boat is on the way",
            None => "Train a fishing boat at a Harbor",
        };
        Inspection {
            title: "Fish shoal".into(),
            detail: format!(
                "Your yield  ·  {} Food per {}s",
                self.world.factions[&self.local_faction].fishing_rate(),
                rise_core::sim::INCOME_SECONDS
            ),
            hint: hint.into(),
            pointer: Pointer::Target,
        }
    }

    fn trade_inspection(&self, kind: RareKind) -> Inspection {
        let f = &self.world.factions[&self.local_faction];
        let spec = kind.spec();
        let income = kind
            .production(f.age, f.nation)
            .map(|r| format!("+{} {}", f.nation.yield_rate(r, RareKind::RATE), r.label()))
            .collect::<Vec<_>>()
            .join("  ·  ");
        Inspection {
            title: format!("{}  ·  Rare trade", spec.label),
            detail: format!("{income} per 30s"),
            hint: format!("Merchant  ·  {}", spec.discount.label()),
            pointer: Pointer::Target,
        }
    }

    fn entity_inspection(&self, id: EntityId) -> Option<Inspection> {
        if let Some(unit) = self.world.units.get(&id) {
            return Some(self.unit_inspection(unit));
        }
        self.world
            .buildings
            .get(&id)
            .map(|b| self.building_inspection(b))
    }

    fn unit_inspection(&self, u: &Unit) -> Inspection {
        let owner = &self.world.factions[&u.owner];
        let label = u.kind.era_label(owner.age);
        let rank = u.service.rank();
        let title = if rank == rise_core::sim::Rank::Regular {
            label.into()
        } else {
            format!("{} {label}", rank.label())
        };
        let mut card = Inspection {
            title,
            detail: format!(
                "{} / {} HP  ·  {}",
                u.hp,
                self.world.unit_spec(u).max_hp,
                owner.nation.spec().name
            ),
            hint: catalog::activity(&self.world, u).into(),
            pointer: Pointer::Select,
        };
        if let Some(summary) = self.pact_hint(u.owner) {
            card.hint = summary;
        } else if u.owner != self.local_faction && self.world.allied(self.local_faction, u.owner) {
            card.hint = "Allied unit".into();
        } else if u.owner != self.local_faction {
            self.target_card(&mut card, "Rival unit", u.id);
        }
        card
    }

    pub(super) fn pact_hint(&self, owner: rise_core::FactionId) -> Option<String> {
        let state = self.world.negotiation(self.local_faction, owner)?;
        (state.phase == rise_core::sim::PactPhase::Signed).then(|| {
            format!(
                "{} · {}s of peace",
                state.proposal.terms.label(),
                state.seconds()
            )
        })
    }

    fn building_title(&self, b: &Building) -> String {
        if let Some(name) = b.city_name {
            if self.world.is_capital(b.id) {
                return format!("{name}  ·  Capital");
            }
            return name.to_string();
        }
        b.wonder
            .map_or(b.kind.spec().label, |w| w.spec().label)
            .into()
    }

    fn building_inspection(&self, b: &Building) -> Inspection {
        let mut card = Inspection {
            title: self.building_title(b),
            detail: format!(
                "{} / {} HP  ·  {}",
                b.hp,
                b.kind.spec().max_hp,
                self.world.factions[&b.owner].nation.spec().name
            ),
            hint: "Click to select".into(),
            pointer: Pointer::Select,
        };
        if let Some(contest) = self.contest_card(b, &card.title) {
            return contest;
        }
        if let Some(summary) = self.pact_hint(b.owner) {
            card.hint = summary;
        } else if b.owner != self.local_faction && self.world.allied(self.local_faction, b.owner) {
            card.hint = "Allied building".into();
        } else if b.owner != self.local_faction {
            self.target_card(&mut card, "Rival building", b.id);
        } else if self.has_selected_citizen() && self.world.can_repair(self.local_faction, b.id) {
            card.hint = format!(
                "Repair  ·  1 timber per {} HP",
                rise_core::sim::REPAIR_PER_TIMBER
            );
            card.pointer = Pointer::Target;
        } else if let Some(slots) = self.world.worker_slots(b.id) {
            card.hint = if slots.available() > 0 {
                format!("{} open jobs  ·  Assign citizens", slots.available())
            } else {
                "Fully staffed".into()
            };
        } else if let Some(attack) = b.kind.attack_spec() {
            card.hint = format!("Defends within {} tiles", attack.range / FIXED_SCALE);
        }
        card
    }

    fn wonder_inspection(&self, kind: rise_core::WonderKind, tile: (i32, i32)) -> Inspection {
        use rise_core::sim::WonderBlock;
        let w = &self.world;
        let owner = self.local_faction;
        let site = w.check_wonder(owner, kind, tile);
        let detail = match site {
            Ok(Some(city)) => {
                let seconds = w.wonder_forecast(owner, kind).map_or(0, |f| f.seconds);
                format!("Defend {} for {seconds}s", self.city_label(city))
            }
            Ok(None) => "Instant construction".to_owned(),
            Err(WonderBlock::Resources) => "Insufficient resources".into(),
            Err(WonderBlock::Site(reason)) => self.placement_error(BuildingKind::Wonder, reason),
            Err(WonderBlock::InProgress) => "Finish the current project first".into(),
            Err(WonderBlock::Age) => format!("Requires {}", kind.spec().min_age.label()),
            Err(WonderBlock::Taken) => "Already built".into(),
        };
        Inspection {
            title: kind.spec().label.into(),
            detail,
            hint: if site.is_ok() {
                self.growth_hint(BuildingKind::Wonder, tile)
            } else {
                "Cannot build here".into()
            },
            pointer: if site.is_ok() {
                Pointer::Build
            } else {
                Pointer::Blocked
            },
        }
    }

    fn site_guidance(&self, kind: BuildingKind) -> Inspection {
        let detail = if matches!(kind, BuildingKind::City | BuildingKind::Fort) {
            if self.world.mission_site(kind).is_some() {
                "Scout the marked area and check for open ground.".into()
            } else {
                "Scout farther or choose a clear tile.".into()
            }
        } else if let Some(boost) = rise_core::sim::Improvement::for_building(kind) {
            format!(
                "Try a city with a working {} and room for an upgrade.",
                boost.workplace.spec().label
            )
        } else {
            "Choose an open plot near a secure city.".into()
        };
        Inspection {
            title: kind.spec().label.into(),
            detail: format!("No suggested site. {detail}"),
            hint: "Choose a site manually".into(),
            pointer: Pointer::Blocked,
        }
    }

    fn site_inspection(&self, choice: BuildChoice, tile: (i32, i32)) -> Inspection {
        if let BuildChoice::Wonder(kind) = choice {
            return self.wonder_inspection(kind, tile);
        }
        let kind = choice.building_kind();
        let site = self.world.check_site(self.local_faction, kind, tile);
        let placement = self.placement_commands(choice, tile);
        let valid = placement.is_some();
        let detail = match site {
            Err(reason) => self.placement_error(kind, reason),
            Ok(()) if kind == BuildingKind::Mine => {
                let quote = self.world.site_cost(self.local_faction, kind, tile);
                let price = if valid { "Cost" } else { "Requires" };
                let ground =
                    if quote.timber < self.world.building_cost(self.local_faction, kind).timber {
                        "Hill discount"
                    } else {
                        "Standard site"
                    };
                format!("{ground}  ·  {price} {} Timber", quote.timber)
            }
            Ok(()) if !valid => self.missing_requirements(kind, tile),
            Ok(()) if matches!(kind, BuildingKind::City | BuildingKind::Fort) => {
                let extent = self.world.factions[&self.local_faction].claim_radius(kind);
                let inner = kind.attack_spec().map_or("District", |_| "Defense");
                let range = kind
                    .attack_spec()
                    .map_or(rise_core::sim::CITY_ECONOMIC_RADIUS, |attack| attack.range)
                    / FIXED_SCALE;
                format!("{inner} {range} tiles  ·  Claim up to {extent}")
            }
            Ok(()) => match self.world.workplace_capacity(kind, tile) {
                Some(n) => format!(
                    "Space for {n} {}",
                    if n == 1 { "citizen" } else { "citizens" }
                ),
                None => self
                    .district_label()
                    .unwrap_or_else(|| "Suitable site".into()),
            },
        };
        Inspection {
            title: self.placement_title(choice, placement.as_deref()),
            detail,
            hint: if valid {
                self.growth_hint(kind, tile)
            } else {
                "Cannot build here".into()
            },
            pointer: if valid {
                Pointer::Build
            } else {
                Pointer::Blocked
            },
        }
    }

    fn missing_requirements(&self, kind: BuildingKind, tile: (i32, i32)) -> String {
        let cost = self.world.site_cost(self.local_faction, kind, tile);
        let bank = self.world.factions[&self.local_faction].resources;
        super::shortfall(bank, cost)
            .unwrap_or_else(|| "No idle citizen  ·  Select an available worker".into())
    }

    fn growth_hint(&self, kind: BuildingKind, tile: (i32, i32)) -> String {
        if let Some(survey) = self.world.frontier_survey(self.local_faction, kind, tile) {
            return surveyed_land(&survey);
        }
        let Some(id) = self.world.economic_city_for(self.local_faction, kind, tile) else {
            return if kind == BuildingKind::City {
                "Click to found a town".into()
            } else {
                "Outside a district  ·  Click to build".into()
            };
        };
        let Some(growth) = self.world.city_development(id) else {
            return "Click to build".into();
        };
        let city = self.city_label(id);
        if let Some(next) = growth.advances_with(kind) {
            return format!(
                "{city} → {}  ·  +{} population",
                next.label(),
                next.population_bonus() - growth.tier().population_bonus()
            );
        }
        if let Some(next) = growth.tier().next()
            && !growth.includes(kind)
        {
            return format!(
                "{city}  ·  {}/{} toward {}",
                growth.variety() + 1,
                next.building_types(),
                next.label()
            );
        }
        format!("{city}  ·  Click to build")
    }

    fn placement_error(&self, kind: BuildingKind, reason: PlacementBlock) -> String {
        match reason {
            PlacementBlock::Locked => requirement(kind),
            PlacementBlock::Water => "Choose dry land".into(),
            PlacementBlock::MissingShore => "Choose a shore tile beside open water".into(),
            PlacementBlock::NearbyHarbor { tiles } => {
                format!("Leave {tiles} tiles between harbors")
            }
            PlacementBlock::Crossing => "Keep the bridge clear for traffic".into(),
            PlacementBlock::OutsideBorder => frontier_hint(kind).into(),
            PlacementBlock::Crowded => "Leave room between buildings and trade goods".into(),
            PlacementBlock::Unexplored => "Scout this land first".into(),
            PlacementBlock::CityLimit => "Research Civic for another city".into(),
            PlacementBlock::CitySpacing { tiles } => format!("Leave {tiles} tiles between cities"),
            PlacementBlock::MissingOil => "Choose an untapped oil field".into(),
            PlacementBlock::MissingForest => "Build next to a forest".into(),
            PlacementBlock::OutsideDistrict => "Choose a site near a secure city".into(),
            PlacementBlock::DistrictTaken(id) => {
                format!("{} already has this district", self.city_label(id))
            }
        }
    }
}

fn surveyed_land(survey: &rise_core::sim::FrontierSurvey) -> String {
    let mut line = Vec::new();
    if survey.first_on_island {
        line.push("New island".to_owned());
    }
    let tiles = survey.open_tiles().len();
    if tiles == 0 {
        return if survey.unseen > 0 {
            "No neutral land in sight. Scout farther to check.".into()
        } else {
            "No neutral land in reach".into()
        };
    }
    let noun = if tiles == 1 { "tile" } else { "tiles" };
    line.push(format!("{tiles} known neutral {noun}"));
    for (count, label) in [
        (survey.rare_goods, "Rare goods"),
        (survey.oil, "Oil"),
        (survey.landmarks, "Landmarks"),
    ] {
        if count > 0 {
            line.push(format!("{label} {count}"));
        }
    }
    line.join("  ·  ")
}

fn frontier_hint(kind: BuildingKind) -> &'static str {
    if kind == BuildingKind::City {
        "Choose free land beyond rival borders"
    } else if kind == BuildingKind::Fort {
        "Choose a site closer to your frontier"
    } else {
        "Build within your borders"
    }
}

pub(crate) fn requirement(kind: BuildingKind) -> String {
    kind.requirement().map_or_else(
        || "Unavailable".into(),
        |req| {
            format!(
                "{}  ·  {} {}",
                req.age.label(),
                req.track.label(),
                req.level
            )
        },
    )
}
