use super::*;
use nsh_core::{ApproxTextEngine, Core, Points, Size, element::Root};

#[test]
fn a_paused_match_inspects_resource_sites_without_waiting_for_a_simulation_tick() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<Inspect>(|| ()));
    let batch = core.commit().expect("inspection view");
    assert!(crate::test_ui::text_node(&batch, "Inspected").is_some());
}

#[component]
fn Inspect() -> impl IntoElement {
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut game = MatchState::skirmish(71, "Player", SoloSetup::new(rise_core::Nation::Rome));
    ctrl.paused.set(true);
    ctrl.hud.set(game.hud());
    let site = game
        .world
        .discovered_rares(game.local_faction)
        .next()
        .unwrap();
    let kind = site.kind;
    let (x, y) = game.camera.world_to_screen(site.pos);
    apply_match_action(ctrl, &mut game, &Action::Hover { x, y });
    assert_eq!(ctrl.hud.get().hovered_rare, Some(kind));
    assert_eq!(game.world.tick.0, 0);
    text("Inspected")
}

#[test]
fn planning_while_paused_reserves_resources_and_queue_slots_without_production() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<Plans>(|| ()));
    let batch = core.commit().expect("plans view");
    assert!(crate::test_ui::text_node(&batch, "Planned").is_some());
}

#[component]
fn Plans() -> impl IntoElement {
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut game = MatchState::skirmish(71, "Player", SoloSetup::new(rise_core::Nation::Rome));
    ctrl.paused.set(true);
    ctrl.hud.set(game.hud());
    let capital = QuickSelect::Building(rise_core::BuildingKind::City);
    apply_match_action(ctrl, &mut game, &Action::QuickSelect(capital));
    let before = ctrl.hud.get().resources;
    let citizen = UnitKind::Citizen;
    let cost = ctrl.hud.get().catalog.unit(citizen).unwrap().cost;
    for n in 1..=2 {
        apply_match_action(ctrl, &mut game, &Action::QueueTrain(citizen));
        let hud = ctrl.hud.get();
        assert_eq!(hud.resources.food, before.food - n * cost.food);
        assert_eq!(
            hud.production,
            Some((citizen, citizen.spec().train_ticks, n as usize))
        );
    }
    apply_match_action(
        ctrl,
        &mut game,
        &Action::Tactical(TacticalAction::Production(
            crate::match_state::ProductionAction::CancelLast,
        )),
    );
    assert_eq!(ctrl.hud.get().production.unwrap().2, 1);
    assert_eq!(game.world.tick.0, 0);
    game.tick_solo();
    assert_eq!(
        game.hud().production,
        Some((citizen, citizen.spec().train_ticks - 1, 1))
    );
    text("Planned")
}

#[test]
fn locating_a_campaign_target_keeps_scout_orders_and_fog_intact() {
    use rise_core::sim::Chapter;
    for chapter in [Chapter::Bridgehead, Chapter::Lifeline] {
        let mut game = MatchState::campaign(chapter, "Me");
        game.quick_select(QuickSelect::Unit(UnitKind::Scout));
        let selection = game.selected.clone();
        let zone = game.world.mission_zone().unwrap();
        let original = game.world.checksum();
        apply_camera(&mut game, CameraAction::FocusObjective);
        assert_eq!(game.selected, selection);
        assert!(!game.selected.is_empty());
        assert_eq!(game.world.checksum(), original);
        let (x, y) = game.camera.world_to_screen(zone.center);
        assert!((x - game.camera.viewport_w / 2.).abs() <= 1.);
        assert!((y - game.camera.viewport_h / 2.).abs() <= 1.);
    }
}

#[test]
fn the_economy_panel_handles_citizens_and_construction_before_the_clock_resumes() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<Economy>(|| ()));
    let batch = core.commit().expect("economy view");
    assert!(crate::test_ui::text_node(&batch, "Managed").is_some());
}

#[component]
fn Economy() -> impl IntoElement {
    use crate::match_state::ledger::Directive;
    use rise_core::{BuildingKind, Nation, ResourceKind, sim::Opening};
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut setup = SoloSetup::new(Nation::Greece);
    setup.settings.opening = Opening::Industrial;
    let game = MatchState::skirmish(6, "Home", setup);
    let mut rt = Runtime {
        replay: None,
        session: SessionMode::Solo,
        match_state: Some(game),
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    };
    let panel = Panel::Economy(ResourceKind::Food);
    ctrl.panel.set(panel);
    let state = rt.match_state.as_ref().unwrap();
    ctrl.hud.set(state.hud());
    ctrl.refresh_ledger(state);
    let before = ctrl.ledger.get();
    let city = before.cities[0].id;
    let farm = before
        .sources
        .iter()
        .find(|site| site.slots.is_some())
        .unwrap()
        .source
        .id;
    assert_eq!(before.cities[0].extension, Some(BuildingKind::Granary));
    assert_eq!(ctrl.running(&rt.session), None);
    let mut issue = |directive| ledger::direct(ctrl, &mut rt, directive);
    issue(Directive::citizen(city));
    assert_eq!(ctrl.ledger.get().cities[0].queue, 1);
    issue(Directive::Release(farm));
    assert_eq!(ctrl.hud.get().idle_citizens, 1);
    assert!(ctrl.ledger.get().regular_income() < before.regular_income());
    issue(Directive::Assign(farm));
    assert_eq!(ctrl.hud.get().idle_citizens, 0);
    assert_eq!(ctrl.ledger.get().regular_income(), before.regular_income());
    let build = Directive::Build {
        city,
        kind: BuildingKind::Granary,
    };
    issue(build);
    assert_eq!(ctrl.panel.get(), panel);
    issue(Directive::Release(farm));
    issue(build);
    assert_eq!(ctrl.panel.get(), Panel::Battlefield);
    assert!(ctrl.hud.get().can_build);
    assert_eq!(
        ctrl.hud.get().command_mode,
        crate::match_state::CommandMode::Place(BuildChoice::Building(BuildingKind::Granary))
    );
    assert_eq!(rt.match_state.as_ref().unwrap().world.tick.0, 0);
    text("Managed")
}

#[test]
fn the_council_can_propose_and_withdraw_a_law_before_resuming_the_clock() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<Assembly>(|| ()));
    let batch = core.commit().expect("council view");
    assert!(crate::test_ui::text_node(&batch, "Debated").is_some());
}

#[component]
fn Assembly() -> impl IntoElement {
    use rise_core::{
        Nation,
        sim::{CouncilOrder, Law, Opening, Seat},
    };
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut setup = SoloSetup::new(Nation::Rome);
    setup.settings.opening = Opening::Industrial;
    let game = MatchState::skirmish(16, "Home", setup);
    let rt = Rc::new(RefCell::new(Runtime {
        replay: None,
        session: SessionMode::Solo,
        match_state: Some(game),
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    }));
    let issue = |control| session::handle(ctrl, &rt, control);
    issue(Control::Panel(Panel::Council(Seat::Charter)));
    let before = ctrl.hud.get();
    assert!(ctrl.running(&rt.borrow().session).is_none());
    assert!(before.seat_blocks[0].is_none());
    let terms = before.council.price(Seat::Charter);
    let proposal = Control::Council(CouncilOrder::Propose(Law::RoyalGuard));
    issue(proposal);
    let vote = ctrl.hud.get();
    let bill = vote.council.pending().unwrap();
    assert_eq!(
        vote.resources.wealth,
        before.resources.wealth - terms.cost.wealth
    );
    assert_eq!(bill.remaining, terms.ticks);
    assert_eq!(bill.law, Law::RoyalGuard);
    issue(proposal);
    assert_eq!(vote.resources, ctrl.hud.get().resources);
    assert!(ctrl.notice.get().is_some());
    issue(Control::Council(CouncilOrder::Withdraw));
    assert_eq!(ctrl.hud.get().resources, before.resources);
    assert_eq!(ctrl.hud.get().council, before.council);
    assert_eq!(ctrl.hud.get().tick, 0);
    issue(Control::Panel(Panel::Battlefield));
    assert_eq!(ctrl.running(&rt.borrow().session), Some(Speed::Normal));
    text("Debated")
}

#[test]
fn city_planning_offers_missing_infrastructure_and_locates_existing_sites() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<CityPlanning>(|| ()));
    let batch = core.commit().expect("city plan");
    assert!(crate::test_ui::text_node(&batch, "Surveyed").is_some());
}

#[component]
fn CityPlanning() -> impl IntoElement {
    use crate::match_state::ledger::Directive;
    use rise_core::{BuildingKind, Nation, Vec2};
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut game = MatchState::skirmish(7, "Home", SoloSetup::new(Nation::Rome));
    game.quick_select(QuickSelect::Building(BuildingKind::City));
    let city = game.selected[0];
    let (x, y) = game.world.buildings[&city].tile;
    game.world.apply_command(
        game.local_faction,
        &Command::Build {
            kind: BuildingKind::Barracks,
            tile: (x - 3, y),
        },
    );
    let rt = Rc::new(RefCell::new(Runtime {
        replay: None,
        session: SessionMode::Solo,
        match_state: Some(game),
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    }));
    let issue = |control| session::handle(ctrl, &rt, control);
    let panel = Panel::Cities(city);
    issue(Control::Panel(panel));
    let local = ctrl.ledger.get().cities[0].growth.unwrap();
    assert_eq!(local.variety(), 4);
    let library = local.site(BuildingKind::Library).unwrap();
    issue(Control::Economy(Directive::Locate(library)));
    assert_eq!(
        ctrl.hud.get().selected_building,
        Some(BuildingKind::Library)
    );
    issue(Control::Panel(panel));
    issue(Control::Economy(Directive::Build {
        city,
        kind: BuildingKind::Stable,
    }));
    assert_eq!(ctrl.panel.get(), panel);
    assert!(ctrl.notice.get().is_some());
    issue(Control::Economy(Directive::Build {
        city,
        kind: BuildingKind::Mine,
    }));
    assert_eq!(ctrl.panel.get(), Panel::Battlefield);
    let mut runtime = rt.borrow_mut();
    let state = runtime.match_state.as_mut().unwrap();
    let (sx, sy) = state.camera.world_to_screen(Vec2::from_tile(x + 3, y));
    state.handle_hover(sx, sy);
    let hint = state.hud().inspection.unwrap().hint;
    assert!(
        hint.contains("Roma") && hint.contains("→ City") && hint.contains("+4 population"),
        "{hint}"
    );
    assert_eq!(state.world.tick.0, 0);
    text("Surveyed")
}

#[test]
fn diplomatic_planning_escrows_the_contribution_and_rejects_stale_replies() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<Embassy>(|| ()));
    let batch = core.commit().expect("diplomacy view");
    assert!(crate::test_ui::text_node(&batch, "Negotiated").is_some());
}

#[component]
fn Embassy() -> impl IntoElement {
    use crate::match_state::diplomacy::Relation;
    use rise_core::{
        FactionId, Nation,
        sim::{Accord, EnvoyOrder, Opening, Response},
    };
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut setup = SoloSetup::new(Nation::Rome);
    setup.settings.opening = Opening::Classical;
    let game = MatchState::skirmish(44, "Home", setup);
    let rt = Rc::new(RefCell::new(Runtime {
        replay: None,
        session: SessionMode::Solo,
        match_state: Some(game),
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    }));
    let issue = |control| session::handle(ctrl, &rt, control);
    issue(Control::Panel(Panel::Diplomacy));
    let before = ctrl.hud.get();
    assert!(ctrl.running(&rt.borrow().session).is_none());
    assert!(before.standings.can_negotiate());
    let terms = Accord::Trade;
    let proposal = Control::Envoy(EnvoyOrder::Offer {
        recipient: FactionId(1),
        terms,
    });
    issue(proposal);
    let hud = ctrl.hud.get();
    assert_eq!(
        hud.resources.food,
        before.resources.food - terms.deposit().food
    );
    let (_, relation) = hud.standings.active_talks().unwrap();
    assert!(matches!(relation, Relation::Offered(..)));
    let p = rt
        .borrow()
        .match_state
        .as_ref()
        .unwrap()
        .world
        .envoy(FactionId(0))
        .unwrap()
        .proposal;
    let withdraw = Control::Envoy(EnvoyOrder::Reply {
        proposal: p,
        response: Response::Withdraw,
    });
    issue(withdraw);
    assert_eq!(ctrl.hud.get().resources, before.resources);
    issue(withdraw);
    assert_eq!(ctrl.hud.get().resources, before.resources);
    assert_eq!(ctrl.hud.get().tick, 0);
    assert!(ctrl.notice.get().is_some());
    text("Negotiated")
}

#[test]
fn research_chart_reserves_and_refunds_solo_but_sends_online_orders_to_lockstep() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<Study>(|| ()));
    let batch = core.commit().expect("research planning");
    assert!(crate::test_ui::text_node(&batch, "Studied").is_some());
}

#[component]
fn Study() -> impl IntoElement {
    use rise_core::TechTrack;
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut game = MatchState::skirmish(7, "Home", SoloSetup::new(rise_core::Nation::Rome));
    ctrl.hud.set(game.hud());
    ctrl.panel.set(Panel::Research);
    let before = ctrl.hud.get().resources;
    let project = ResearchProject::Technology(TechTrack::Civic);
    let price = ctrl.hud.get().catalog.project(project).unwrap().cost;
    let study = Action::Research(ResearchOrder::Library(TechTrack::Civic));
    for _ in 0..2 {
        apply_match_action(ctrl, &mut game, &study);
        assert_eq!(ctrl.hud.get().research, [(project, None)]);
        assert_eq!(ctrl.hud.get().resources.food, before.food - price.food);
    }
    apply_match_action(ctrl, &mut game, &Action::AdvanceAge);
    assert_eq!(ctrl.hud.get().research.len(), 1);
    apply_match_action(
        ctrl,
        &mut game,
        &Action::QuickSelect(QuickSelect::Unit(UnitKind::Citizen)),
    );
    assert!(game.selected.is_empty());
    apply_match_action(
        ctrl,
        &mut game,
        &Action::Tactical(TacticalAction::CancelResearch(project)),
    );
    assert_eq!(ctrl.hud.get().resources, before);
    assert!(ctrl.hud.get().research.is_empty());
    assert_eq!(game.world.tick.0, 0);
    ctrl.room_code.set(Some(RoomCode::parse("ABC234").unwrap()));
    apply_match_action(ctrl, &mut game, &study);
    assert!(ctrl.hud.get().research.is_empty());
    assert_eq!(game.pending_commands, [Command::research(TechTrack::Civic)]);
    assert_eq!(game.hud().resources, before);
    text("Studied")
}

#[test]
fn reviewing_a_saved_match_never_changes_a_result_or_its_checkpoint() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<WatchMatch>(|| ()));
    let batch = core.commit().expect("replay host");
    assert!(crate::test_ui::text_node(&batch, "Reviewed").is_some());
}

#[component]
fn WatchMatch() -> impl IntoElement {
    use rise_core::{
        FactionId, Nation, Tick,
        sim::{PRESTIGE_SECONDS, VictoryRule},
    };
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut setup = SoloSetup::new(Nation::China);
    setup.settings.victory = VictoryRule::Prestige;
    let mut game = MatchState::skirmish(955, "Fern", setup);
    let start = Tick(u64::from((PRESTIGE_SECONDS - 19) * TICKS_PER_SECOND));
    game.world.tick = start;
    for _ in 0..16 * TICKS_PER_SECOND {
        game.tick_solo();
    }
    let saved = game.world.checksum();
    SaveSlot::First.write(&game).unwrap();
    let mut game = SaveSlot::First.read().unwrap();
    for _ in 0..3 * TICKS_PER_SECOND {
        game.tick_solo();
    }
    let result = game.world.checksum();
    let end = game.world.tick;
    ctrl.screen.set(Screen::Playing);
    finish_match(ctrl, &game);
    let mut runtime = Runtime {
        session: SessionMode::Solo,
        match_state: Some(game),
        replay: None,
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    };
    replay::handle(ctrl, &mut runtime, ReplayAction::Open);
    assert_eq!(ctrl.screen.get(), Screen::Replay);
    assert_eq!(ctrl.progress.get().unwrap().start, start);
    replay::handle(ctrl, &mut runtime, ReplayAction::Watch(FactionId(1)));
    replay::inspect(ctrl, &mut runtime, &Action::QueueTrain(UnitKind::Citizen));
    replay::inspect(ctrl, &mut runtime, &Action::AdvanceAge);
    replay::advance(ctrl, &mut runtime, 19 * TICKS_PER_SECOND, 1.);
    let progress = ctrl.progress.get().unwrap();
    assert_eq!(progress.viewer, FactionId(1));
    assert_eq!(progress.position, end);
    assert!(ctrl.paused.get() && progress.fault.is_none());
    replay::handle(ctrl, &mut runtime, ReplayAction::Close);
    assert_eq!(ctrl.screen.get(), Screen::Playing);
    assert_eq!(ctrl.panel.get(), Panel::Standings);
    assert_eq!(
        runtime.match_state.as_ref().unwrap().world.checksum(),
        result
    );
    assert_eq!(SaveSlot::First.read().unwrap().world.checksum(), saved);
    assert!(!SaveSlot::Automatic.exists());
    review_at_sample(
        ctrl,
        &mut runtime,
        Tick(start.0 + u64::from(17 * TICKS_PER_SECOND)),
    );
    assert_eq!(
        runtime.match_state.as_ref().unwrap().world.checksum(),
        result
    );
    verify_archived_result(start, end, result);
    text("Reviewed")
}

fn review_at_sample(ctrl: Controller, runtime: &mut Runtime, tick: rise_core::Tick) {
    replay::handle(ctrl, runtime, ReplayAction::OpenAt(tick));
    assert_eq!(ctrl.screen.get(), Screen::Replay);
    assert!(ctrl.paused.get());
    for _ in 0..64 {
        if replay::speed(ctrl).is_none() {
            break;
        }
        replay::advance(ctrl, runtime, 4, 1.);
    }
    let progress = ctrl.progress.get().unwrap();
    assert_eq!(progress.position, tick);
    assert_eq!(progress.seeking, None);
    assert_eq!(progress.fault, None);
    assert!(ctrl.paused.get() && replay::speed(ctrl).is_none());
    replay::handle(ctrl, runtime, ReplayAction::Close);
}

fn verify_archived_result(start: rise_core::Tick, end: rise_core::Tick, result: [u8; 32]) {
    let mut archived = crate::match_state::recording::Replay::read()
        .unwrap()
        .open()
        .unwrap();
    archived.seek_from_nearest(end).unwrap();
    assert!(archived.position() > start);
    while archived.position() < end {
        archived.advance().unwrap();
    }
    assert_eq!(archived.game.world.checksum(), result);
}

#[test]
fn production_controls_keep_the_field_selection_and_cancel_each_purchase_once() {
    let mut ui = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    ui.mount_root(&Root::new::<ProductionDesk>(|| ()));
    let batch = ui.commit().expect("production view");
    assert!(crate::test_ui::text_node(&batch, "Recruited").is_some());
}

#[component]
fn ProductionDesk() -> impl IntoElement {
    use crate::match_state::{
        ledger::{Directive, QueueEdit},
        queues::Task,
    };
    use rise_core::{BuildingKind, Nation, UnitKind};
    let (ctrl, _actions) = Controller::for_ui_test();
    let mut game = MatchState::skirmish(7, "Home", SoloSetup::new(Nation::Rome));
    game.quick_select(QuickSelect::Unit(UnitKind::Scout));
    let selection = game.selected.clone();
    let enemy = game
        .world
        .buildings
        .values()
        .find(|b| b.owner != game.local_faction && b.kind == BuildingKind::City)
        .unwrap()
        .id;
    let rt = Rc::new(RefCell::new(Runtime {
        replay: None,
        session: SessionMode::Solo,
        match_state: Some(game),
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    }));
    let issue = |directive| session::handle(ctrl, &rt, Control::Economy(directive));
    session::handle(ctrl, &rt, Control::Panel(Panel::Production));
    let producer = || ctrl.ledger.get().producers[0].clone();
    let city = producer().id;
    let before = ctrl.hud.get().resources;
    issue(Directive::citizen(enemy));
    assert_eq!(ctrl.hud.get().resources, before);
    assert!(ctrl.notice.get().is_some());
    issue(Directive::citizen(city));
    let after = ctrl.hud.get().resources;
    assert!(after.food < before.food);
    assert_eq!(producer().orders, [UnitKind::Citizen]);
    assert_eq!(
        ctrl.hud.get().jobs[0].task,
        Task::Training(city, UnitKind::Citizen)
    );
    let edit = |change| issue(Directive::Training(city, change));
    edit(QueueEdit::Repeat(UnitKind::Citizen));
    assert_eq!(producer().repeating, Some(UnitKind::Citizen));
    edit(QueueEdit::Finish);
    assert_eq!(producer().repeating, None);
    for _ in 0..2 {
        edit(QueueEdit::CancelLast);
        assert_eq!(ctrl.hud.get().resources, before);
    }
    assert!(ctrl.hud.get().jobs.is_empty());
    assert_eq!(
        rt.borrow().match_state.as_ref().unwrap().selected,
        selection
    );
    issue(Directive::Locate(city));
    assert_eq!(ctrl.panel.get(), Panel::Battlefield);
    assert_eq!(ctrl.hud.get().selected_building, Some(BuildingKind::City));
    text("Recruited")
}

#[test]
fn a_citizen_can_be_ordered_from_the_opening_bar_without_moving_the_camera() {
    let mut ui = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    ui.mount_root(&Root::new::<FirstCitizen>(|| ()));
    let batch = ui.commit().expect("opening view");
    assert!(crate::test_ui::text_node(&batch, "First recruit").is_some());
}

#[component]
fn FirstCitizen() -> impl IntoElement {
    use crate::match_state::ledger::Directive;
    let (ctrl, _actions) = Controller::for_ui_test();
    let game = MatchState::skirmish(7, "Home", SoloSetup::new(rise_core::Nation::Rome));
    let prior = game.hud();
    let before = game.camera;
    let (city, offer) = prior.catalog.opening_city.unwrap();
    let cost = offer.unwrap().cost;
    let food = prior.resources.food;
    ctrl.hud.set(prior);
    let rt = Rc::new(RefCell::new(Runtime {
        replay: None,
        session: SessionMode::Solo,
        match_state: Some(game),
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    }));
    session::handle(ctrl, &rt, Control::Economy(Directive::citizen(city)));
    assert_eq!(ctrl.hud.get().resources.food, food - cost.food);
    assert_eq!(ctrl.hud.get().catalog.incoming_citizens, 1);
    assert_eq!(ctrl.panel.get(), Panel::Battlefield);
    let rt = rt.borrow();
    let game = rt.match_state.as_ref().unwrap();
    assert!(game.selected.is_empty() && game.camera == before);
    text("First recruit")
}

#[test]
fn sound_follows_the_playing_view_and_stops_when_planning_or_inspecting_the_map() {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(1280.), Points(720.)));
    core.mount_root(&Root::new::<Sound>(|| ()));
    let batch = core.commit().expect("soundtrack view");
    assert!(crate::test_ui::text_node(&batch, "Listened").is_some());
}

#[component]
fn Sound() -> impl IntoElement {
    let (ctrl, _actions) = Controller::for_ui_test();
    ctrl.hud.update(|h| {
        h.sound.water = 40;
        h.sound.impact = Some(rise_render::battle::ImpactSound {
            time: rise_core::Tick(76),
            pan: -24,
            trail: rise_render::battle::Trail::Heavy,
            impact: rise_core::sim::Impact::Breached,
        });
    });
    let scene = || ctrl.soundtrack()["scene"].clone();
    assert_eq!(scene()["water"], 40);
    assert_eq!(
        scene()["impact"],
        serde_json::json!({"time":76,"pan":-24,"sound":"collapse"})
    );
    ctrl.paused.set(true);
    assert!(scene().is_null());
    ctrl.paused.set(false);
    ctrl.panel.set(Panel::Research);
    assert!(scene().is_null());
    ctrl.panel.set(Panel::Battlefield);
    ctrl.hud.update(|h| h.map = rise_render::MapMode::Territory);
    assert!(scene().is_null());
    ctrl.hud.update(|h| h.map = rise_render::MapMode::Inset);
    assert_eq!(scene()["water"], 40);
    ctrl.hud.update(|h| h.winner = Some("Egypt".into()));
    assert!(scene().is_null());
    text("Listened")
}
