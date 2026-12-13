use super::{BuildChoice, Inspection, MatchState, Pointer};
use rise_core::{
    BuildingKind, Command, EntityId, ManagementOrder, Staffing, TICKS_PER_SECOND, Vec2,
    sim::{BuildingWork, CREW_LIMIT, Unit},
};

impl MatchState {
    pub(super) fn idle_builder(&self, tile: (i32, i32)) -> Option<EntityId> {
        let owner = self.local_faction;
        let candidates = self
            .world
            .idle_citizens(owner)
            .filter(|u| !self.has_placement_order(u.id))
            .map(|u| u.id)
            .collect::<Vec<_>>();
        self.world
            .builders_for(owner, &candidates, tile)
            .into_iter()
            .next()
    }

    pub(super) fn has_placement_order(&self, id: EntityId) -> bool {
        self.pending_commands
            .iter()
            .filter_map(placement_worker)
            .any(|worker| worker == id)
    }

    pub(super) fn repeat_placement(&mut self, choice: BuildChoice, tile: (i32, i32)) {
        let Some(orders) = self.placement_commands(choice, tile) else {
            return;
        };
        self.selected.retain(|id| {
            !orders
                .iter()
                .filter_map(placement_worker)
                .any(|worker| worker == *id)
        });
        self.pending_commands.extend(orders);
    }

    pub(super) fn construction_commands(
        &self,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> Option<Vec<Command>> {
        let owner = self.local_faction;
        let mut crew = self
            .world
            .builders_for(owner, &self.selected, tile)
            .into_iter()
            .filter(|&id| !self.has_placement_order(id));
        let builder = crew.next().or_else(|| self.idle_builder(tile))?;
        if !self
            .world
            .can_start_construction(owner, builder, kind, tile)
        {
            return None;
        }
        let mut orders = vec![Command::Construct {
            builder,
            kind,
            tile,
        }];
        orders.extend(crew.map(|citizen| Command::assist(citizen, tile)));
        Some(orders)
    }

    pub(super) fn site_at(&self, pos: Vec2) -> Option<rise_render::sites::Worksite> {
        rise_render::sites::Worksite::at(&self.world, self.local_faction, &self.camera, pos)
    }

    pub(super) fn project_at(&self, pos: Vec2) -> Option<BuildingWork> {
        self.site_at(pos)?.crew
    }

    pub(super) fn worksite_inspection(&self, site: rise_render::sites::Worksite) -> Inspection {
        if let Some(work) = site.crew {
            return self.project_inspection(work);
        }
        let owner = &self.world.factions[&site.owner];
        let hint = if site.owner == self.local_faction {
            "Protect the host city to finish the wonder"
        } else if self.world.allied(self.local_faction, site.owner) {
            "Allied project"
        } else if site.kind == BuildingKind::Wonder {
            "Breaching the host city halts construction"
        } else {
            "Construction stops without builders"
        };
        Inspection {
            title: format!("{}  ·  Under construction", site.label),
            detail: format!(
                "{}  ·  {}% complete",
                owner.nation.spec().name,
                ((site.progress * 100.).round() as u32).min(99)
            ),
            hint: self.pact_hint(site.owner).unwrap_or_else(|| hint.into()),
            pointer: Pointer::Target,
        }
    }

    pub(super) fn join_crew(&mut self, pos: Vec2) -> bool {
        if !self.has_selected_citizen() {
            return false;
        }
        let Some(work) = self.project_at(pos) else {
            return false;
        };
        let crew = self
            .world
            .builders_for(self.local_faction, &self.selected, work.tile);
        self.pending_commands.extend(
            crew.into_iter()
                .map(|citizen| Command::assist(citizen, work.tile)),
        );
        true
    }

    pub(super) fn placement_title(
        &self,
        choice: BuildChoice,
        orders: Option<&[Command]>,
    ) -> String {
        let name = choice.label();
        let Some(orders) = orders else {
            return name.into();
        };
        let count = orders.len();
        let Some(ticks) = choice.building_kind().crew_ticks(count) else {
            return name.into();
        };
        let seconds = ticks.div_ceil(TICKS_PER_SECOND);
        if let [Command::Construct { builder, .. }] = orders
            && !self.selected.contains(builder)
        {
            return format!("{name}  ·  Nearest idle citizen  ·  {seconds}s");
        }
        let people = if count == 1 { "builder" } else { "builders" };
        format!("{name}  ·  {count} {people}  ·  {seconds}s")
    }

    pub(super) fn builder_hint(&self, worker: &Unit) -> Option<String> {
        let goal = self.world.construction_target(worker)?;
        let job = self
            .world
            .building_work(self.local_faction)
            .find(|work| work.center() == goal)?;
        Some(format!(
            "{}  ·  {}",
            job.kind.spec().label,
            crew_status(job)
        ))
    }

    fn project_inspection(&self, work: BuildingWork) -> Inspection {
        let (hint, pointer) = if work.assigned == CREW_LIMIT {
            ("Full crew  ·  Select to visit a builder", Pointer::Select)
        } else if self
            .world
            .builders_for(self.local_faction, &self.selected, work.tile)
            .is_empty()
        {
            ("Select more citizens to speed up work", Pointer::Select)
        } else {
            ("Right-click to join the crew", Pointer::Build)
        };
        Inspection {
            title: format!(
                "{}  ·  {} of {CREW_LIMIT} assigned",
                work.kind.spec().label,
                work.assigned
            ),
            detail: crew_status(work),
            hint: hint.into(),
            pointer,
        }
    }
}

fn placement_worker(order: &Command) -> Option<EntityId> {
    let (Command::Construct {
        builder: citizen, ..
    }
    | Command::Manage(ManagementOrder::Staff(
        Staffing::Assist { citizen, .. } | Staffing::NewSite { citizen, .. },
    ))) = order
    else {
        return None;
    };
    Some(*citizen)
}

fn crew_status(work: BuildingWork) -> String {
    let time = work.ticks_left.div_ceil(TICKS_PER_SECOND);
    if work.on_site == 0 {
        return format!("On the way  ·  {time}s to build");
    }
    let saved = work
        .solo_ticks
        .div_ceil(TICKS_PER_SECOND)
        .saturating_sub(time);
    if saved > 0 {
        format!(
            "{} on site  ·  {time}s left  ·  {saved}s faster",
            work.on_site
        )
    } else if work.assigned > work.on_site {
        let coming = work.assigned - work.on_site;
        format!("{time}s left  ·  {coming} on the way")
    } else {
        format!("{} on site  ·  {time}s left", work.on_site)
    }
}

#[cfg(test)]
mod tests {
    use crate::match_state::{BuildChoice, ClickKind, CommandMode, MatchState, queues::Timing};
    use rise_core::{BuildingKind, Nation, UnitKind, Vec2};

    #[test]
    fn placing_with_a_group_and_right_clicking_a_site_both_send_builders() {
        for start in [1, 3] {
            let mut state = MatchState::solo(7, "Player", Nation::Rome);
            let owner = state.local_faction;
            state.world.factions.get_mut(&owner).unwrap().tech.commerce = 1;
            let tile = (11, 9);
            let target = Vec2::from_tile(tile.0, tile.1);
            let workers = state
                .world
                .units
                .values_mut()
                .filter(|u| u.owner == owner && u.kind == UnitKind::Citizen)
                .take(4)
                .map(|u| {
                    u.pos = target;
                    u.id
                })
                .collect::<Vec<_>>();
            state.selected = workers[..start].to_vec();
            state.command_mode = CommandMode::Place(BuildChoice::Building(BuildingKind::Market));
            let (x, y) = state.camera.world_to_screen(target);
            state.handle_click(x, y, ClickKind::Select);
            state.plan_solo();
            let site = state.world.building_work(owner).next().unwrap();
            assert_eq!(site.assigned, start);
            state.selected = workers;
            state.handle_click(x, y, ClickKind::Order);
            assert_eq!(state.pending_commands.len(), 3 - start);
            state.plan_solo();
            let hud = state.hud();
            assert!(hud.jobs.iter().any(|j| matches!(
                j.time,
                Timing::Building {
                    crew: 3,
                    seconds: 14
                }
            )));
            let site = state.world.building_work(owner).next().unwrap();
            assert_eq!(site.on_site, 3);
            assert_eq!(site.ticks_left * 2, site.solo_ticks);
        }
    }

    fn market_in_progress() -> (MatchState, (i32, i32)) {
        let mut game = MatchState::solo(7, "Rome", Nation::Rome);
        let builder_owner = game.local_faction;
        let viewer = rise_core::FactionId(1);
        let tile = (11, 9);
        let point = Vec2::from_tile(tile.0, tile.1);
        game.world
            .factions
            .get_mut(&builder_owner)
            .unwrap()
            .tech
            .commerce = 1;
        let worker = game
            .world
            .units
            .values_mut()
            .find(|u| u.owner == builder_owner && u.kind == UnitKind::Citizen)
            .unwrap();
        worker.pos = Vec2::from_tile(11, 10);
        let order = rise_core::Command::Construct {
            builder: worker.id,
            kind: BuildingKind::Market,
            tile,
        };
        game.world.step(&[(builder_owner, order)]);
        game.local_faction = viewer;
        game.camera.focus_world(point);
        (game, tile)
    }

    #[test]
    fn a_scout_can_inspect_a_rivals_active_site_only_while_in_sight() {
        let (mut game, tile) = market_in_progress();
        let viewer = game.local_faction;
        let (x, y) = game.camera.world_to_screen(Vec2::from_tile(tile.0, tile.1));
        game.handle_hover(x, y);
        let sees_site = |state: &MatchState| {
            state
                .hud()
                .inspection
                .is_some_and(|info| info.title.contains("Market"))
        };
        let visit = |game: &mut MatchState| {
            game.world.vision.get_mut(&viewer).unwrap().reveal_circle(
                &game.world.map,
                tile.0,
                tile.1,
                0,
            );
        };
        assert!(!sees_site(&game));
        visit(&mut game);
        assert!(sees_site(&game));
        let card = game.hud().inspection.unwrap();
        assert!(card.detail.contains('%') && card.detail.contains("Roman"));
        assert!(!card.hint.contains("join") && !card.title.contains("assigned"));
        game.handle_click(x, y, ClickKind::Select);
        assert!(game.selected.is_empty());
        game.world
            .vision
            .get_mut(&viewer)
            .unwrap()
            .decay_to_explored();
        assert!(!sees_site(&game));
        let duration = BuildingKind::Market.construction_ticks().unwrap();
        for _ in 1..duration - 1 {
            game.world.step(&[]);
        }
        visit(&mut game);
        let card = game.hud().inspection.unwrap();
        assert!(card.detail.contains("99% complete"), "{}", card.detail);
    }

    #[test]
    fn a_timed_project_without_a_selected_builder_uses_the_nearest_idle_citizen() {
        let mut game = MatchState::solo(7, "Rome", Nation::Rome);
        let owner = game.local_faction;
        let workers: Vec<_> = game
            .world
            .units
            .values()
            .filter(|u| u.owner == owner && u.kind == UnitKind::Citizen)
            .map(|u| u.id)
            .collect();
        let market = BuildChoice::Building(BuildingKind::Market);
        let tile = (11, 9);
        let point = Vec2::from_tile(tile.0, tile.1);
        game.world.factions.get_mut(&owner).unwrap().tech.commerce = 1;
        game.quick_select(crate::match_state::QuickSelect::Building(
            BuildingKind::Library,
        ));
        let (x, y) = game.camera.world_to_screen(point);
        let keep = game.selected.clone();
        game.start_build(market);
        game.handle_hover(x, y);
        game.handle_click(x, y, ClickKind::Select);
        assert!(game.pending_commands.is_empty());
        assert_eq!(game.command_mode, CommandMode::Place(market));
        assert!(
            game.hud()
                .inspection
                .unwrap()
                .detail
                .contains("idle citizen")
        );
        for (id, pos) in [(workers[0], Vec2::from_tile(6, 7)), (workers[1], point)] {
            let worker = game.world.units.get_mut(&id).unwrap();
            worker.order = rise_core::Order::Idle;
            worker.pos = pos;
        }
        assert!(
            game.hud()
                .inspection
                .unwrap()
                .title
                .contains("idle citizen")
        );
        game.handle_click(x, y, ClickKind::Select);
        game.plan_solo();
        assert_eq!(game.command_mode, CommandMode::Select);
        assert_eq!(game.selected, keep);
        assert_eq!(
            game.world.building_work(owner).next().unwrap().builder,
            workers[1]
        );
        assert!(game.world.units[&workers[0]].is_idle_citizen());
    }

    #[test]
    fn shift_placement_spreads_selected_workers_over_farms_and_keeps_invalid_clicks_free() {
        let mut state = MatchState::solo(7, "Player", Nation::Rome);
        let owner = state.local_faction;
        let farm = BuildingKind::Farm;
        state.selected = state
            .world
            .units
            .values_mut()
            .filter(|u| u.owner == owner && u.kind == UnitKind::Citizen)
            .take(2)
            .map(|u| {
                u.order = rise_core::Order::Idle;
                u.id
            })
            .collect();
        let workers = state.selected.clone();
        let choice = BuildChoice::Building(farm);
        state.start_build(choice);
        for (tile, click, remaining) in [
            ((11, 9), ClickKind::Toggle, 1),
            ((11, 9), ClickKind::Toggle, 1),
            ((8, 11), ClickKind::Select, 0),
        ] {
            let pos = Vec2::from_tile(tile.0, tile.1);
            let (x, y) = state.camera.world_to_screen(pos);
            let valid = state.world.can_place_building(owner, farm, tile);
            state.handle_click(x, y, click);
            assert_eq!(state.pending_commands.len(), usize::from(valid));
            state.plan_solo();
            assert_eq!(state.idle_citizen_count(), remaining);
            if click == ClickKind::Toggle {
                assert_eq!(state.command_mode, CommandMode::Place(choice));
            }
        }
        assert_eq!(state.command_mode, CommandMode::Select);
        let jobs: Option<std::collections::BTreeSet<_>> = workers
            .into_iter()
            .map(|id| {
                let rise_core::Order::Work(site) = state.world.units[&id].order else {
                    return None;
                };
                Some(state.world.buildings[&site].tile)
            })
            .collect();
        assert_eq!(jobs, Some([(11, 9), (8, 11)].into()));
    }

    #[test]
    fn paused_match_uses_the_working_pose_when_restored() {
        let mut state = MatchState::solo(7, "Home", Nation::Rome);
        let worker = state
            .world
            .units
            .values()
            .find(|u| u.owner == state.local_faction && state.world.labor_at_site(u).is_some())
            .unwrap()
            .id;
        let world = state.world.clone();
        state.resync_world(world);
        let unit = &state.world.units[&worker];
        assert_ne!(
            state.battle.actor(&state.world, unit),
            rise_render::art::Sprite::actor(&state.world, unit)
        );
    }
}
