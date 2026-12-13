use crate::test_ui::{text_bounds, text_node};
use std::cell::RefCell;

use async_channel::Receiver;
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountBatch, MountItem, Points, Size,
    element::Root, prelude::*,
};
use rise_core::sim::{AllegianceStatus, IncomeReading};
use rise_core::{
    Age, BuildingKind, EntityId, FactionId, ResearchOrder, ResourceKind, Resources,
    TICKS_PER_SECOND, TechTrack, UnitKind,
};
use rise_net::{PlayerId, RoomCode, SeatInfo, SeatKind};

use crate::game::{Action, Controller, Screen};
use crate::match_state::{BuildChoice, CommandMode, HudState, QuickSelect, TowerResearch};

#[derive(Clone, Copy)]
enum SessionView {
    Empty,
    Playing,
    Home,
    Save,
    Incompatible,
}

#[derive(Clone, Copy)]
enum Fixture {
    Session(SessionView),
    HostLobby,
    GuestLobby,
    Setup(fn(Controller)),
    Plan(rise_core::sim::Landscape),
    SelectedLibrary,
    SelectedCitizen,
    Income,
    SelectedWatchtower(AllegianceStatus),
    MilitaryPlacement(BuildingKind, Age, u8),
    MilitaryProducer(BuildingKind),
}

thread_local! {
    static FIXTURE: std::cell::Cell<Fixture> = const { std::cell::Cell::new(Fixture::Session(SessionView::Empty)) };
    static TEST_ACTIONS: RefCell<Option<Receiver<Action>>> = const { RefCell::new(None) };
}

#[component]
fn TestHarness() -> impl IntoElement {
    let (ctrl, actions) = Controller::for_ui_test();
    TEST_ACTIONS.with(|state| *state.borrow_mut() = Some(actions));
    configure_fixture(ctrl, FIXTURE.with(std::cell::Cell::get));
    view()
        .flex_1()
        .child(super::root(ctrl))
        .child(
            view()
                .on_press(move || ctrl.screen.set(Screen::Playing))
                .child(text("Begin test match")),
        )
        .child(
            view()
                .on_press(move || ctrl.screen.set(Screen::Home))
                .child(text("Return to harbor")),
        )
        .child(
            view()
                .on_press(move || {
                    ctrl.lobby.update(|l| {
                        l.seats = vec![
                            SeatInfo {
                                faction: FactionId(0),
                                nation: rise_core::Nation::Rome,
                                name: "Offline".into(),
                                kind: SeatKind::Human {
                                    player: PlayerId([2; 32]),
                                    connected: false,
                                },
                            },
                            SeatInfo {
                                faction: FactionId(1),
                                nation: rise_core::Nation::Greece,
                                name: "AI".into(),
                                kind: SeatKind::Ai,
                            },
                        ]
                    });
                })
                .child(text("Update Seats")),
        )
}

fn setup_plan(ctrl: Controller, landscape: rise_core::sim::Landscape) {
    use crate::{match_state::MatchState, skirmish::SoloSetup};
    let mut setup = SoloSetup::new(rise_core::Nation::Rome);
    setup.settings.landscape = landscape;
    let game = MatchState::skirmish(7, "Home", setup);
    let cities = game.ledger(ResourceKind::Food);
    let id = cities.cities[0].id;
    ctrl.ledger.set(cities);
    ctrl.hud.set(game.hud());
    ctrl.panel.set(crate::game::Panel::Cities(id));
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn city_plan_only_offers_harbors_on_navigable_maps() {
    use rise_core::sim::Landscape::{Archipelago, Heartland, Riverlands};
    for (map, coast) in [(Heartland, false), (Archipelago, true), (Riverlands, true)] {
        let (_, batch) = mount_test_ui(Fixture::Plan(map));
        assert!(text_node(&batch, "City plan").is_some());
        assert!(text_node(&batch, "Mine").is_some());
        assert_eq!(text_node(&batch, "Harbor").is_some(), coast, "{map:?}");
    }
}

#[test]
fn diplomacy_lists_the_partners_city_count() {
    let (_, batch) = mount_test_ui(Fixture::Setup(setup_embassy));
    assert!(
        batch
            .items
            .iter()
            .any(|item| matches!(item,MountItem::Text{text,..} if text.text.contains("1 city  ·")))
    );
}

fn setup_embassy(ctrl: Controller) {
    use crate::{match_state::MatchState, skirmish::SoloSetup};
    let mut setup = SoloSetup::new(rise_core::Nation::Rome);
    setup.settings.opening = rise_core::sim::Opening::Classical;
    let game = MatchState::skirmish(7, "Home", setup);
    ctrl.hud.set(game.hud());
    ctrl.panel.set(crate::game::Panel::Diplomacy);
    ctrl.screen.set(Screen::Playing);
}

fn setup_reign(ctrl: Controller) {
    let state = rise_core::crown::Reign::new(
        86,
        rise_core::Nation::Japan,
        rise_core::ai::Difficulty::Standard,
    );
    ctrl.reign.set(Some(state.into()));
    ctrl.screen.set(Screen::Crown);
}

#[test]
fn map_orders_select_a_province_and_the_funding_for_the_next_battle() {
    use crate::game::CrownAction;
    use rise_core::crown::{Funding, Province};
    let (mut core, map) = mount_at(Fixture::Setup(setup_reign), 1440., 900.);
    assert!(text_node(&map, "Crown of Tides").is_some());
    assert!(text_node(&map, "Take Haven").is_some());
    assert!(press(&mut core, &map, "Dawnwood"));
    let selected = changed_batch(&mut core);
    assert!(text_node(&selected, "Take Dawnwood").is_some());
    assert!(press(&mut core, &map, "Patronage"));
    let funded = changed_batch(&mut core);
    assert!(press(&mut core, &funded, "Take Dawnwood  ·  3 coins"));
    assert!(matches!(
        actions().try_recv().unwrap(),
        Action::Crown(CrownAction::Sail(Province::Dawnwood, Funding::Patronage))
    ));
}

#[test]
fn small_crown_map_allows_an_immediate_charter() {
    use rise_core::crown::{Dispatch, Province};
    let (mut core, map) = mount_at(Fixture::Setup(setup_reign), 320., 570.);
    assert!(press(&mut core, &map, "Sign charter  ·  7 coins"));
    assert!(matches!(
        actions().try_recv().unwrap(),
        Action::Crown(crate::game::CrownAction::Order(Dispatch::Charter(
            Province::Haven
        )))
    ));
}

fn setup_tower(ctrl: Controller, allegiance: AllegianceStatus) {
    ctrl.hud.set(HudState {
        selected_building: Some(BuildingKind::Watchtower),
        tower_research: Some(TowerResearch {
            tower: EntityId(42),
            allegiance,
            cost: Resources::new(0, 0, 17, 23, 0, 0),
            damage: 9,
        }),
        selected_count: 1,
        selected_label: "Watchtower".into(),
        ..HudState::default()
    });
    ctrl.screen.set(Screen::Playing);
}

fn setup_session(ctrl: Controller, page: SessionView) {
    use crate::game::Panel;
    use crate::match_state::{MatchState, SaveSlot};
    match page {
        SessionView::Empty => return,
        SessionView::Incompatible => {
            nsh_core::storage::Storage::set_item("rise.save", "corrupt").unwrap();
            return;
        }
        SessionView::Playing => ctrl.panel.set(Panel::Menu),
        SessionView::Save | SessionView::Home => {
            let game = MatchState::campaign(rise_core::sim::Chapter::Landfall, "Fern");
            SaveSlot::Second.write(&game).unwrap();
            if matches!(page, SessionView::Home) {
                return;
            }
            ctrl.panel.set(Panel::Saves);
        }
    }
    ctrl.screen.set(Screen::Playing);
}

fn configure_fixture(ctrl: Controller, fixture: Fixture) {
    match fixture {
        Fixture::Session(page) => setup_session(ctrl, page),
        Fixture::Setup(configure) => configure(ctrl),
        Fixture::Plan(landscape) => setup_plan(ctrl, landscape),
        Fixture::Income => {
            ctrl.hud.set(commerce_fixture());
            ctrl.screen.set(Screen::Playing);
        }
        Fixture::SelectedLibrary | Fixture::SelectedCitizen => {
            let citizen = matches!(fixture, Fixture::SelectedCitizen);
            ctrl.hud.set(HudState {
                can_build: citizen,
                selected_building: (!citizen).then_some(BuildingKind::Library),
                selected_count: 1,
                selected_label: if citizen { "Citizen" } else { "Library" }.into(),
                idle_citizens: if citizen { 2 } else { 0 },
                ..HudState::default()
            });
            ctrl.screen.set(Screen::Playing);
        }
        Fixture::MilitaryPlacement(kind, age, military) => {
            ctrl.hud.set(military_placement(kind, age, military));
            ctrl.screen.set(Screen::Playing);
        }
        Fixture::MilitaryProducer(kind) => {
            ctrl.hud.set(military_producer(kind));
            ctrl.screen.set(Screen::Playing);
        }
        Fixture::SelectedWatchtower(allegiance) => setup_tower(ctrl, allegiance),
        Fixture::HostLobby | Fixture::GuestLobby => {
            ctrl.room_code
                .set(Some(RoomCode::parse("ABC234").expect("valid room code")));
            ctrl.lobby.update(|l| {
                l.seats = vec![SeatInfo {
                    faction: FactionId(0),
                    nation: rise_core::Nation::Rome,
                    name: "Rome".into(),
                    kind: SeatKind::Human {
                        player: PlayerId([1; 32]),
                        connected: true,
                    },
                }]
            });
            ctrl.is_host.set(matches!(fixture, Fixture::HostLobby));
            ctrl.screen.set(Screen::Lobby);
        }
    }
}

fn military_placement(kind: BuildingKind, age: Age, military: u8) -> HudState {
    let mut hud = HudState {
        can_build: true,
        age,
        command_mode: CommandMode::Place(BuildChoice::Building(kind)),
        ..HudState::default()
    };
    hud.tech.military = military;
    hud
}

fn military_producer(kind: BuildingKind) -> HudState {
    HudState {
        age: Age::Classical,
        selected_building: Some(kind),
        selected_count: 1,
        selected_label: kind.spec().label.into(),
        ..HudState::default()
    }
}

fn commerce_fixture() -> HudState {
    let mut hud = HudState::default();
    for (kind, earned, limit, capped) in [
        (ResourceKind::Food, 70, Some(70), true),
        (ResourceKind::Timber, 12, Some(70), false),
        (ResourceKind::Knowledge, 85, None, false),
    ] {
        hud.income[kind as usize] = IncomeReading {
            earned,
            withheld: 0,
            limit,
            capped,
        };
    }
    hud
}

fn mount_test_ui(fixture: Fixture) -> (Core<ApproxTextEngine>, MountBatch) {
    mount_at(fixture, 900., 700.)
}

fn mount_at(fixture: Fixture, w: f32, h: f32) -> (Core<ApproxTextEngine>, MountBatch) {
    FIXTURE.with(|mode| mode.set(fixture));
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(w), Points(h)));
    core.mount_root(&Root::new::<TestHarness>(|| ()));
    let batch = core.commit().expect("mount should emit views");
    (core, batch)
}

fn mount_app() -> MountBatch {
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(900.0), Points(700.0)));
    core.mount_root(&Root::new::<crate::App>(|| ()));
    core.commit().expect("app mount should emit views")
}

fn changed_batch(core: &mut Core<ApproxTextEngine>) -> MountBatch {
    core.commit()
        .expect("state change should update mounted views")
}

fn press(core: &mut Core<ApproxTextEngine>, batch: &MountBatch, label: &str) -> bool {
    let Some(mut node) = text_node(batch, label) else {
        return false;
    };
    while !core.listens(node, EventKind::Press) {
        let parent = crate::test_ui::parent(batch, node);
        let Some(parent) = parent else { return false };
        node = parent;
    }
    core.component_event(node, EventKind::Press, &EventPayload::None)
}

fn actions() -> Receiver<Action> {
    TEST_ACTIONS.with(|state| state.borrow().as_ref().expect("mounted actions").clone())
}

fn press_in_fixture(fixture: Fixture, label: &str) -> Action {
    let (mut core, batch) = mount_test_ui(fixture);
    assert!(press(&mut core, &batch, label), "{label}");
    actions().try_recv().expect("button dispatch")
}

const CITY_HINT: &str = "City  ·  Expand into neutral land at least six tiles from other cities.  ·  310 Food, 310 Timber  ·  27s";

fn developed_city(ctrl: Controller) {
    let mut h = commerce_fixture();
    h.resources.knowledge = 1234567;
    h.resources.oil = 123456;
    h.pop_used = 124;
    h.pop_cap = 248;
    ctrl.hud.set(h);
    ctrl.hint.set(Some(CITY_HINT.into()));
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn long_construction_hints_fit_the_command_bar() {
    for (w, h) in [
        (390., 844.),
        (320., 440.),
        (668., 375.),
        (844., 390.),
        (1440., 905.),
    ] {
        let (_, view) = mount_at(Fixture::Setup(developed_city), w, h);
        for label in [CITY_HINT, "Menu"] {
            let b = text_bounds(&view, label);
            let right = b.origin.x.0 + b.size.width.0;
            assert!(
                b.origin.x.0 >= 0. && right <= w,
                "{label} ends at {right} on {w}×{h}"
            );
        }
    }
}

#[test]
fn compact_stockpiles_link_to_the_corresponding_economy_panel() {
    use crate::game::{Control, Panel};
    let (mut core, field) = mount_at(Fixture::Setup(developed_city), 390., 844.);
    for label in ["1.2M", "123k", "+70 CAP"] {
        let b = text_bounds(&field, label);
        assert!(b.origin.x.0 >= 0. && b.origin.x.0 + b.size.width.0 <= 390.);
    }
    assert!(press(&mut core, &field, "1.2M"));
    assert!(matches!(
        actions().try_recv(),
        Ok(Action::Session(Control::Panel(Panel::Economy(
            ResourceKind::Knowledge
        ))))
    ));
}

#[test]
fn resource_strip_distinguishes_capped_and_uncapped_income() {
    let (_, batch) = mount_test_ui(Fixture::Income);
    assert!(text_node(&batch, "Income / 30s game time").is_some());
    assert!(text_node(&batch, "+70/70 CAPPED").is_some());
    assert!(text_node(&batch, "+12/70").is_some());
    assert!(text_node(&batch, "+85 uncapped").is_some());
}

#[test]
fn mounted_app_starts_on_home() {
    let app = mount_app();
    for label in ["RISE", "Host Online", "Play Solo Skirmish"] {
        assert!(text_node(&app, label).is_some(), "{label}");
    }
}

#[test]
fn starting_a_match_mounts_the_battlefield_in_place_of_the_harbor() {
    let (mut core, home) = mount_test_ui(Fixture::Session(SessionView::Empty));
    let has_component = |batch: &MountBatch, label: &str| {
        batch
            .items
            .iter()
            .any(|item| matches!(item,MountItem::Component{name,..} if name.as_ref()==label))
    };
    assert!(has_component(&home, "rise.harbor"));
    assert!(press(&mut core, &home, "Begin test match"));
    let play = changed_batch(&mut core);
    assert!(has_component(&play, "rise.viewport"));
    assert!(press(&mut core, &home, "Return to harbor"));
    let back = changed_batch(&mut core);
    assert!(has_component(&back, "rise.harbor"));
}

fn setup_previous_skirmish(_ctrl: Controller) {
    use crate::skirmish::{MapNumber, SoloSetup};
    let mut setup = SoloSetup::new(rise_core::Nation::Japan);
    setup.settings.landscape = rise_core::sim::Landscape::Archipelago;
    setup.cycle_teams();
    setup.difficulty = rise_core::ai::Difficulty::Veteran;
    setup.take_seat(setup.seats().nth(2).unwrap());
    let rival = setup.opponents().next().unwrap();
    setup.assign(rival, rise_core::Nation::Persia);
    setup.save(MapNumber::read("002451").unwrap()).unwrap();
}

fn next_skirmish() -> Result<crate::skirmish::SoloSetup, &'static str> {
    let Action::StartSolo {
        setup: crate::game::Solo::Skirmish(s),
        ..
    } = actions().try_recv().unwrap()
    else {
        return Err("expected a solo skirmish");
    };
    Ok(s)
}

fn check_previous_lineup(setup: crate::skirmish::SoloSetup) {
    assert_eq!(setup.player().id(), FactionId(2));
    assert_eq!(setup.nation, rise_core::Nation::Japan);
    assert_eq!(setup.lineup(), "2 vs 2");
    assert_eq!(setup.difficulty, rise_core::ai::Difficulty::Veteran);
    assert_eq!(setup.map, None);
    assert_eq!(
        setup.nation_for(setup.opponents().next().unwrap()),
        rise_core::Nation::Persia
    );
}

#[test]
fn free_play_selects_a_single_nation_and_leaves_the_skirmish_lineup_alone()
-> Result<(), &'static str> {
    use crate::game::Solo;
    use rise_core::sim::Landscape;
    for (width, height) in [(1440., 900.), (390., 844.)] {
        let (mut core, home) = mount_at(Fixture::Setup(setup_previous_skirmish), width, height);
        assert!(press(&mut core, &home, "Free Play"));
        let plan = changed_batch(&mut core);
        assert!(text_node(&plan, "PLAYERS").is_none());
        assert!(text_node(&plan, "DIFFICULTY").is_none());
        assert!(press(&mut core, &plan, "STARTING AGE"));
        assert!(press(&mut core, &plan, "LANDSCAPE"));
        assert!(press(&mut core, &plan, "Start building"));
        let Action::StartSolo {
            name,
            setup: Solo::FreePlay(draft),
        } = actions().try_recv().unwrap()
        else {
            return Err("expected Free Play");
        };
        let world = draft.start(&name);
        assert!(world.is_free_play());
        assert_eq!(world.settings().landscape, Landscape::Highlands);
        assert_eq!(world.factions[&FactionId(0)].age, Age::Classical);
        assert_eq!(
            world.factions[&FactionId(0)].nation,
            rise_core::Nation::Japan
        );
        assert!(press(&mut core, &plan, "Back"));
        let home = changed_batch(&mut core);
        assert!(press(&mut core, &home, "Play Solo Skirmish"));
        check_previous_lineup(next_skirmish()?);
    }
    Ok(())
}

#[test]
fn quick_play_reuses_the_rules_but_only_last_match_repeats_the_map() -> Result<(), &'static str> {
    let (mut core, home) = mount_at(Fixture::Setup(setup_previous_skirmish), 1200., 850.);
    assert!(press(&mut core, &home, "Play Solo Skirmish"));
    let setup = next_skirmish()?;
    check_previous_lineup(setup);
    assert!(press(&mut core, &home, "Match settings"));
    let atlas = changed_batch(&mut core);
    assert!(press(&mut core, &atlas, "Defaults"));
    let reset = changed_batch(&mut core);
    assert!(text_node(&reset, "Heartland").is_some());
    assert!(press(&mut core, &atlas, "Start match"));
    let standard = next_skirmish()?;
    assert_eq!(standard.lineup(), "1 rival");
    assert_eq!(standard.settings, rise_core::sim::Skirmish::default());
    assert!(press(&mut core, &atlas, "Last match"));
    let restored = changed_batch(&mut core);
    assert!(text_node(&restored, "Archipelago").is_some());
    assert!(press(&mut core, &atlas, "Start match"));
    let mut previous = next_skirmish()?;
    assert_eq!(
        previous.map.take(),
        crate::skirmish::MapNumber::read("002451")
    );
    assert_eq!(previous, setup);
    Ok(())
}

#[test]
fn moving_to_a_rival_capital_updates_the_player_and_keeps_the_nations() -> Result<(), &'static str>
{
    let (mut core, home) = mount_at(Fixture::Session(SessionView::Empty), 1200., 850.);
    assert!(press(&mut core, &home, "Match settings"));
    let atlas = changed_batch(&mut core);
    assert!(press(&mut core, &atlas, "Rival"));
    let switch = changed_batch(&mut core);
    assert!(press(&mut core, &switch, "Start here"));
    let here = changed_batch(&mut core);
    assert!(text_node(&here, "2  ·  You  ·  Romans").is_some());
    assert!(press(&mut core, &atlas, "Start match"));
    let setup = next_skirmish()?;
    assert_eq!(setup.player().id(), FactionId(1));
    let world = setup.start(setup.map.unwrap().seed(), "Home");
    assert_eq!(world.factions[&FactionId(1)].name, "Home");
    assert_eq!(
        world.factions[&FactionId(1)].nation,
        rise_core::Nation::Rome
    );
    assert_eq!(
        world.factions[&FactionId(0)].nation,
        rise_core::Nation::Egypt
    );
    Ok(())
}

#[test]
fn custom_skirmish_launches_with_the_displayed_map_and_roster() -> Result<(), &'static str> {
    let (mut core, home) = mount_at(Fixture::Session(SessionView::Empty), 1200., 850.);
    assert!(press(&mut core, &home, "Match settings"));
    let atlas = changed_batch(&mut core);
    assert!(text_node(&atlas, "MAP NUMBER").is_some());
    assert!(press(&mut core, &atlas, "Heartland"));
    let next = changed_batch(&mut core);
    assert!(text_node(&next, "Highlands").is_some());
    assert!(press(&mut core, &atlas, "Rival"));
    let pick = changed_batch(&mut core);
    assert!(text_node(&pick, "2  ·  Rival  ·  Egyptians").is_some());
    assert!(press(&mut core, &atlas, "Japanese"));
    let choice = changed_batch(&mut core);
    assert!(text_node(&choice, "2  ·  Rival  ·  Japanese").is_some());
    assert!(press(&mut core, &atlas, "Start match"));
    let s = next_skirmish()?;
    let number = s.map.unwrap();
    let world = s.start(number.seed(), "Home");
    assert_eq!(
        world.settings().landscape,
        rise_core::sim::Landscape::Highlands
    );
    assert_eq!(
        world.factions[&FactionId(1)].nation,
        rise_core::Nation::Japan
    );
    Ok(())
}

#[test]
fn mounted_home_button_dispatches_host_action() {
    assert!(matches!(
        press_in_fixture(Fixture::Session(SessionView::Empty), "Host Online"),
        Action::HostOnline { .. }
    ));
}

#[test]
fn mounted_host_lobby_updates_seats_and_dispatches_actions() {
    let (mut core, host) = mount_test_ui(Fixture::HostLobby);
    let actions = actions();
    for expected in [
        "Room ABC234",
        "P1: Rome",
        "Human (ready)",
        "Start Match",
        "+ Add AI",
        "Leave",
    ] {
        assert!(text_node(&host, expected).is_some(), "{expected}");
    }

    assert!(press(&mut core, &host, "Update Seats"));
    let updated = changed_batch(&mut core);
    for expected in ["P1: Offline", "Human (offline)", "P2: AI", "AI Empire"] {
        assert!(text_node(&updated, expected).is_some(), "{expected}");
    }

    assert!(press(&mut core, &host, "+ Add AI"));
    assert!(matches!(actions.try_recv(), Ok(Action::AddAi)));
    assert!(press(&mut core, &host, "Start Match"));
    assert!(matches!(actions.try_recv(), Ok(Action::StartLobbyMatch)));
}

#[test]
fn mounted_guest_has_only_leave_and_dispatches_it() {
    let (mut core, guest) = mount_test_ui(Fixture::GuestLobby);
    let actions = actions();
    for label in ["Room ABC234", "P1: Rome", "Human (ready)", "Leave"] {
        assert!(text_node(&guest, label).is_some(), "{label}");
    }
    for label in ["Start Match", "+ Add AI"] {
        assert!(text_node(&guest, label).is_none(), "{label}");
    }
    assert!(press(&mut core, &guest, "Leave"));
    assert!(matches!(actions.try_recv(), Ok(Action::Leave)));
}

#[test]
fn selecting_a_library_opens_the_research_palette() {
    assert!(matches!(
        press_in_fixture(Fixture::SelectedLibrary, "Civic 0"),
        Action::Research(ResearchOrder::Library(TechTrack::Civic))
    ));
}

#[test]
fn selecting_a_watchtower_offers_allegiance_for_that_tower() {
    assert!(matches!(
        press_in_fixture(Fixture::SelectedWatchtower(AllegianceStatus::Available), "Research Allegiance (17 metal, 23 wealth)"),
        Action::Research(ResearchOrder::Allegiance { tower }) if tower == EntityId(42)
    ));
}

#[test]
fn watchtower_shows_allegiance_progress_and_completion() {
    let (_, researching) = mount_test_ui(Fixture::SelectedWatchtower(
        AllegianceStatus::Researching(TICKS_PER_SECOND + 1),
    ));
    assert!(text_node(&researching, "Allegiance research: 2s").is_some());
    let (_, completed) = mount_test_ui(Fixture::SelectedWatchtower(AllegianceStatus::Complete));
    assert!(text_node(&completed, "Allegiance complete: 9 HP attrition per pulse").is_some());
}

#[test]
fn narrow_screens_give_builders_one_scrollable_list_and_a_find_menu() {
    for (w, h) in [(320., 440.), (390., 844.), (844., 390.)] {
        let (mut core, batch) = mount_at(Fixture::SelectedCitizen, w, h);
        let mut rendered = Vec::new();
        let (id, height) = batch
            .items
            .iter()
            .find_map(|item| {
                let MountItem::ScrollContent { id, size } = item else {
                    return None;
                };
                (size.height.0 > 100.).then_some((*id, size.height.0))
            })
            .expect("scrollable build list");
        for y in (0..height as usize).step_by(48) {
            core.set_scroll_offset(id, Point::new(Points(0.), Points(y as f32)), 0);
            rendered.extend(core.commit());
        }
        for label in ["Farm", "Granary", "Fort", "Oil Well"] {
            assert!(
                std::iter::once(&batch)
                    .chain(&rendered)
                    .any(|frame| text_node(frame, label).is_some()),
                "{w} × {h}  {label}"
            );
        }
        assert!(press(&mut core, &batch, "Find"));
        let menu = changed_batch(&mut core);
        assert!(text_node(&menu, "Citizen").is_some());
        assert!(press(&mut core, &menu, "Library"));
        assert!(matches!(
            actions().try_recv(),
            Ok(Action::QuickSelect(QuickSelect::Building(
                BuildingKind::Library
            )))
        ));
    }
}

#[test]
fn selecting_a_citizen_opens_the_build_palette() {
    for (label, building) in [
        ("Farm", BuildingKind::Farm),
        ("Granary", BuildingKind::Granary),
        ("Lumber Mill", BuildingKind::LumberMill),
        ("Smelter", BuildingKind::Smelter),
        ("Watchtower", BuildingKind::Watchtower),
        ("Stable", BuildingKind::Stable),
        ("Siege Factory", BuildingKind::SiegeFactory),
    ] {
        assert!(matches!(
            press_in_fixture(Fixture::SelectedCitizen, label),
            Action::StartBuild(BuildChoice::Building(kind)) if kind == building
        ));
    }
}

#[test]
fn classical_military_buildings_show_requirements_and_producer_commands() {
    for (building, level, units) in [
        (BuildingKind::Stable, 1, &[UnitKind::Cavalry][..]),
        (
            BuildingKind::SiegeFactory,
            2,
            &[UnitKind::Siege, UnitKind::SupplyWagon][..],
        ),
    ] {
        for (age, military) in [(Age::Ancient, level), (Age::Classical, level - 1)] {
            let (_, ui) = mount_test_ui(Fixture::MilitaryPlacement(building, age, military));
            let requirement = format!(
                "{} requires Classical Age and Military {level}",
                building.spec().label
            );
            assert!(text_node(&ui, &requirement).is_some(), "{requirement}");
        }
        let (_, ui) = mount_test_ui(Fixture::MilitaryPlacement(building, Age::Classical, level));
        let placing = format!(
            "Placing: {} (click in borders, Esc to cancel)",
            building.spec().label
        );
        assert!(text_node(&ui, &placing).is_some(), "{placing}");

        let (_, ui) = mount_test_ui(Fixture::MilitaryProducer(building));
        assert!(text_node(&ui, "Right-click ground to set a rally flag.").is_some());
        for &unit in units {
            let label = format!("+ {}", unit.era_label(Age::Classical));
            assert!(matches!(
                press_in_fixture(Fixture::MilitaryProducer(building), &label),
                Action::QueueTrain(kind) if kind == unit
            ));
        }
    }
}

#[test]
fn quick_select_dispatches_the_selected_target() {
    for (title, expected) in [
        ("Idle 2", QuickSelect::IdleCitizen),
        ("Scout", QuickSelect::Unit(UnitKind::Scout)),
        ("Army", QuickSelect::Army),
        ("Next unit", QuickSelect::Military),
        ("Library", QuickSelect::Building(BuildingKind::Library)),
    ] {
        assert!(matches!(
            press_in_fixture(Fixture::SelectedCitizen, title),
            Action::QuickSelect(target) if target == expected
        ));
    }
    let (mut core, wide) = mount_at(Fixture::SelectedCitizen, 1440., 900.);
    assert!(text_node(&wide, "Idle 2").is_some());
    assert!(press(&mut core, &wide, "."));
    assert!(matches!(
        actions().try_recv(),
        Ok(Action::QuickSelect(QuickSelect::IdleCitizen))
    ));
    assert!(press(&mut core, &wide, "Tab"));
    assert!(matches!(
        actions().try_recv(),
        Ok(Action::Camera(crate::game::CameraAction::Labels(
            rise_render::sites::SiteLabels::Manage
        )))
    ));
}

#[test]
fn chapter_picker_displays_objectives_and_starts_the_chosen_scenario() {
    let (mut core, home) = mount_test_ui(Fixture::Session(SessionView::Empty));
    assert!(press(&mut core, &home, "Campaign"));
    let chooser = changed_batch(&mut core);
    assert!(text_node(&chooser, "First Harvest").is_some());
    assert!(press(&mut core, &chooser, "III"));
    let third = changed_batch(&mut core);
    assert!(text_node(&third, "The Lantern Isles").is_some());
    assert!(text_node(&third, "◆   Fish 2 shoals at once").is_some());
    assert!(press(&mut core, &chooser, "VI"));
    let sixth = changed_batch(&mut core);
    assert!(text_node(&sixth, "The Northern Crossing").is_some());
    assert!(press(&mut core, &chooser, "VIII"));
    let finale = changed_batch(&mut core);
    assert!(text_node(&finale, "The Last Assembly").is_some());
    assert!(press(&mut core, &chooser, "IV"));
    let fourth = changed_batch(&mut core);
    assert!(text_node(&fourth, "The Long Watch").is_some());
    assert!(press(&mut core, &chooser, "Play chapter"));
    assert!(matches!(
        actions().try_recv().unwrap(),
        Action::StartSolo {
            setup: crate::game::Solo::Campaign(rise_core::sim::Chapter::LongWatch),
            ..
        }
    ));
}

#[test]
fn learn_to_play_launches_the_opening_chapter() {
    let action = press_in_fixture(Fixture::Session(SessionView::Empty), "Learn to play");
    assert!(matches!(
        action,
        Action::StartSolo {
            setup: crate::game::Solo::Campaign(rise_core::sim::Chapter::Landfall),
            ..
        }
    ));
}

fn setup_research(ctrl: Controller) {
    let state = crate::match_state::MatchState::skirmish(
        7,
        "Home",
        crate::skirmish::SoloSetup::new(rise_core::Nation::Rome),
    );
    ctrl.hud.set(state.hud());
    ctrl.panel.set(crate::game::Panel::Research);
    ctrl.screen.set(Screen::Playing);
}

fn standard_goals(ctrl: Controller) {
    setup_research(ctrl);
    ctrl.panel.set(crate::game::Panel::Standings);
}

fn pinned_science(ctrl: Controller) {
    setup_research(ctrl);
    ctrl.objective.set(Some(rise_core::sim::Victory::Science));
    ctrl.panel.set(crate::game::Panel::Battlefield);
}

fn free_play_goals(ctrl: Controller) {
    use crate::skirmish::{MapNumber, SoloSetup};
    let map = MapNumber::read("002451").unwrap();
    let plan = SoloSetup::new(rise_core::Nation::Japan).free_play(map);
    let game = crate::match_state::MatchState::free_play(plan, "Home");
    ctrl.hud.set(game.hud());
    ctrl.panel.set(crate::game::Panel::Standings);
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn free_play_offers_optional_milestones_and_live_history() {
    use crate::game::{Control, Panel};
    for (width, height) in [(1440., 905.), (380., 740.)] {
        let (mut core, goals) = mount_at(Fixture::Setup(free_play_goals), width, height);
        for label in [
            "Free Play",
            "Territory",
            "Science",
            "Wonders",
            "History",
            "Peak income",
            "Heartland  ·  Map 002451  ·  0 trade roads",
        ] {
            assert!(text_node(&goals, label).is_some(), "{label}");
        }
        for label in ["Conquest", "Treaties", "Watch replay"] {
            assert!(text_node(&goals, label).is_none(), "{label}");
        }
        assert!(press(&mut core, &goals, "Track"));
        assert!(matches!(
            actions().try_recv().unwrap(),
            Action::Session(Control::Panel(Panel::Battlefield))
        ));
    }
}

#[test]
fn goal_instructions_have_room_to_read_on_a_phone() {
    for (width, height) in [(320., 440.), (390., 844.), (844., 390.)] {
        let (_, batch) = mount_at(Fixture::Setup(standard_goals), width, height);
        let measure = text_bounds(
            &batch,
            "Breach rival capitals and move in land troops to hold them.",
        )
        .size
        .width
        .0;
        assert!(
            measure >= 200.,
            "Only {measure} points for goal text on a {width} point screen"
        );
    }
}

#[test]
fn tracking_returns_to_the_field_and_the_suggested_study_opens_without_spending() {
    use crate::game::{Control, Panel};
    for (width, height) in [(1440., 905.), (380., 740.)] {
        let (mut core, board) = mount_at(Fixture::Setup(standard_goals), width, height);
        for label in ["Conquest", "Territory", "Wonders", "Science"] {
            assert!(text_node(&board, label).is_some(), "{label}");
        }
        assert!(press(&mut core, &board, "Track"));
        assert!(matches!(
            actions().try_recv().unwrap(),
            Action::Session(Control::Panel(Panel::Battlefield))
        ));
        assert!(actions().is_empty());
        let (mut core, guide) = mount_at(Fixture::Setup(pinned_science), width, height);
        assert!(press(&mut core, &guide, "Research Science 1"));
        assert!(matches!(
            actions().try_recv().unwrap(),
            Action::Session(Control::Panel(Panel::Research))
        ));
        assert!(actions().is_empty());
    }
}

#[test]
fn the_research_purchase_is_in_view_on_short_screens() {
    for (width, height) in [
        (320., 440.),
        (844., 390.),
        (667., 375.),
        (390., 740.),
        (1440., 905.),
    ] {
        let (_, batch) = mount_at(Fixture::Setup(setup_research), width, height);
        let button = text_bounds(&batch, "Start Science 1");
        let bottom = button.origin.y.0 + button.size.height.0;
        assert!(
            bottom < height - 24.,
            "Purchase at {bottom} on {width}×{height}"
        );
        assert!(button.origin.x.0 >= 0. && button.origin.x.0 + button.size.width.0 < width);
    }
}

#[test]
fn research_chart_links_future_age_unlocks_to_the_first_actionable_level() {
    for (w, h) in [(1440., 905.), (360., 736.)] {
        let (mut core, chart) = mount_at(Fixture::Setup(setup_research), w, h);
        assert!(text_node(&chart, "Start Science 1").is_some());
        assert!(press(&mut core, &chart, "Industrial"));
        let industry = changed_batch(&mut core);
        assert!(text_node(&industry, "+ Science 3").is_some());
        assert!(
            text_node(
                &industry,
                "Complete two technologies before advancing to the Classical Age."
            )
            .is_some()
        );
        assert!(press(&mut core, &industry, "Airfield"));
        let science = changed_batch(&mut core);
        assert!(text_node(&science, "Science 3").is_some());
        assert!(press(&mut core, &science, "Start Science 1"));
        assert!(matches!(
            actions().try_recv().unwrap(),
            Action::Research(ResearchOrder::Library(TechTrack::Science))
        ));
    }
}

#[test]
fn research_opens_from_both_the_library_and_the_age_readout() {
    use crate::game::{Control, Panel};
    for key in ["Tech tree", "Ancient Age"] {
        assert!(matches!(
            press_in_fixture(Fixture::SelectedLibrary, key),
            Action::Session(Control::Panel(Panel::Research))
        ));
    }
}

fn setup_wonders(ctrl: Controller) {
    use crate::match_state::MatchState;
    let mut state = MatchState::skirmish(
        222,
        "Home",
        crate::skirmish::SoloSetup::new(rise_core::Nation::Rome),
    );
    let f = state.world.factions.get_mut(&state.local_faction).unwrap();
    f.age = Age::Enlightenment;
    f.resources = Resources::new(1600, 1600, 1600, 1600, 1600, 0);
    ctrl.hud.set(state.hud());
    ctrl.panel.set(crate::game::Panel::Wonders);
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn the_gallery_shows_sponsor_forecasts_and_opens_the_right_placement_tool() {
    use crate::game::{Control, Panel};
    use rise_core::WonderKind;
    for (w, h) in [(1440., 905.), (380., 760.)] {
        let (mut core, board) = mount_at(Fixture::Setup(setup_wonders), w, h);
        assert!(text_node(&board, "World wonders").is_some());
        assert!(text_node(&board, "Orbital Port").is_some());
        assert!(press(&mut core, &board, "Hall of Reason"));
        let change = changed_batch(&mut core);
        assert!(change.items.iter().any(|item|matches!(item,MountItem::Text{text,..} if text.text.contains("+15 population") && text.text.contains("9-tile radius"))));
        assert!(text_node(&change, "Sponsored by Roma   ·   +30 Knowledge every 30s").is_some());
        assert!(press(&mut core, &change, "Choose site"));
        assert!(matches!(
            actions().try_recv().unwrap(),
            Action::Session(Control::Panel(Panel::Battlefield))
        ));
        assert!(matches!(
            actions().try_recv().unwrap(),
            Action::StartBuild(BuildChoice::Wonder(WonderKind::HallOfReason))
        ));
    }
}

#[test]
fn leaving_without_saving_requires_confirmation_and_can_be_canceled() {
    let (mut core, menu) = mount_test_ui(Fixture::Session(SessionView::Playing));
    assert!(press(&mut core, &menu, "Exit without saving"));
    assert!(actions().is_empty());
    let prompt = changed_batch(&mut core);
    assert!(press(&mut core, &prompt, "Cancel"));
    let menu = changed_batch(&mut core);
    assert!(actions().is_empty());
    assert!(press(&mut core, &menu, "Exit without saving"));
    let prompt = changed_batch(&mut core);
    assert!(press(&mut core, &prompt, "Discard and exit"));
    assert!(matches!(actions().try_recv(), Ok(Action::Leave)));
}

#[test]
fn a_manual_save_can_be_identified_and_loaded_from_the_harbor() {
    let (mut core, home) = mount_test_ui(Fixture::Session(SessionView::Home));
    assert!(press(&mut core, &home, "Saved games"));
    let book = changed_batch(&mut core);
    assert!(text_node(&book, "Slot 2   ·   First Harvest").is_some());
    assert!(press(&mut core, &book, "Load"));
    assert!(matches!(
        actions().try_recv(),
        Ok(Action::Session(crate::game::Control::Resume(
            crate::match_state::SaveSlot::Second
        )))
    ));
}

#[test]
fn an_unreadable_save_cannot_be_loaded_and_deletion_can_be_canceled() {
    let (mut core, home) = mount_test_ui(Fixture::Session(SessionView::Incompatible));
    assert!(press(&mut core, &home, "Saved games"));
    let book = changed_batch(&mut core);
    assert!(text_node(&book, "Load").is_none());
    assert!(press(&mut core, &book, "Delete"));
    let prompt = changed_batch(&mut core);
    assert!(press(&mut core, &prompt, "Cancel"));
    let canceled = changed_batch(&mut core);
    assert!(press(&mut core, &canceled, "Delete"));
    let prompt = changed_batch(&mut core);
    assert!(press(&mut core, &prompt, "Delete save"));
    let empty = changed_batch(&mut core);
    assert!(text_node(&empty, "No saved games on this device.").is_some());
    assert!(actions().is_empty());
}

#[test]
fn a_save_can_only_be_replaced_after_confirmation() {
    use crate::game::Control;
    use crate::match_state::SaveSlot;
    let (mut core, book) = mount_test_ui(Fixture::Session(SessionView::Save));
    assert!(text_node(&book, "Slot 1   ·   Empty").is_some());
    assert!(press(&mut core, &book, "Replace"));
    assert!(actions().is_empty());
    let prompt = changed_batch(&mut core);
    assert!(press(&mut core, &prompt, "Replace save"));
    assert!(matches!(
        actions().try_recv(),
        Ok(Action::Session(Control::Save(SaveSlot::Second)))
    ));
}

#[test]
fn nation_comparison_previews_all_six_and_only_changes_the_launch_on_confirmation() {
    use rise_core::Nation;
    for (choice, nation) in [("Back", Nation::Rome), ("Choose nation", Nation::Persia)] {
        let (mut core, home) = mount_at(Fixture::Session(SessionView::Empty), 1200., 820.);
        assert!(press(&mut core, &home, "Romans"));
        let gallery = changed_batch(&mut core);
        for candidate in Nation::ALL {
            assert!(text_node(&gallery, candidate.spec().name).is_some());
            assert!(text_node(&gallery, candidate.spec().summary).is_some());
        }
        assert!(press(&mut core, &gallery, "Persians"));
        let preview = changed_batch(&mut core);
        assert!(text_node(&preview, Nation::Persia.spec().power_name).is_some());
        assert!(press(&mut core, &gallery, choice));
        let _update = changed_batch(&mut core);
        assert!(press(&mut core, &home, "Play Solo Skirmish"));
        let action = actions().try_recv().unwrap();
        assert!(
            matches!(action, Action::StartSolo {setup:crate::game::Solo::Skirmish(s),..} if s.nation == nation)
        );
    }
}

fn setup_production(ctrl: Controller) {
    use crate::match_state::{MatchState, ledger::Ledger};
    let mut state = MatchState::skirmish(
        7,
        "Home",
        crate::skirmish::SoloSetup::new(rise_core::Nation::Rome),
    );
    state.quick_select(QuickSelect::Building(BuildingKind::City));
    state.queue_train(UnitKind::Citizen);
    state
        .pending_commands
        .push(rise_core::Command::research(TechTrack::Science));
    state.plan_solo();
    ctrl.hud.set(state.hud());
    ctrl.ledger.set(Ledger {
        producers: state.training_sites(),
        ..Ledger::default()
    });
    ctrl.panel.set(crate::game::Panel::Production);
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn queues_list_projects_and_target_the_requested_producer_on_desktop_and_phone() {
    use crate::{
        game::{Control, Panel},
        match_state::ledger::{Directive, QueueEdit},
    };
    assert!(matches!(
        press_in_fixture(Fixture::SelectedLibrary, "Queues"),
        Action::Session(Control::Panel(Panel::Production))
    ));
    for (w, h) in [(1440., 905.), (360., 736.)] {
        let (mut core, view) = mount_at(Fixture::Setup(setup_production), w, h);
        assert!(text_node(&view, "Production").is_some());
        assert!(text_node(&view, "Science").is_some());
        let receive = actions();
        let mut city = None;
        for (title, action) in [
            ("+ Citizen", QueueEdit::Recruit(UnitKind::Citizen)),
            ("Repeat Citizen", QueueEdit::Repeat(UnitKind::Citizen)),
            ("Cancel last Citizen", QueueEdit::CancelLast),
        ] {
            assert!(press(&mut core, &view, title), "{title}");
            let actual = receive.try_recv().unwrap();
            assert!(
                matches!(actual, Action::Session(Control::Economy(Directive::Training(id,edit)))
                if edit==action && *city.get_or_insert(id)==id)
            );
        }
    }
}

fn setup_opening(ctrl: Controller) {
    let state = crate::match_state::MatchState::skirmish(
        17,
        "Home",
        crate::skirmish::SoloSetup::new(rise_core::Nation::Rome),
    );
    ctrl.hud.set(state.hud());
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn opening_choices_are_purchases_with_no_selection_and_guidance_is_not_duplicated() {
    use crate::game::Control;
    use crate::match_state::ledger::{Directive, QueueEdit};
    let opening = Fixture::Setup(setup_opening);
    let (_, batch) = mount_test_ui(opening);
    let hints = batch
        .items
        .iter()
        .filter(
            |item| matches!(item,MountItem::Text{text,..} if text.text.contains("Science reduces")),
        )
        .count();
    assert_eq!(hints, 1);
    let (mut core, wide) = mount_at(opening, 1440., 905.);
    assert!(text_node(&wide, "Need 2 tech").is_some());
    assert!(press(&mut core, &wide, "Classical Age"));
    assert!(matches!(actions().try_recv().unwrap(), Action::AdvanceAge));
    for track in [TechTrack::Science, TechTrack::Civic] {
        let label = format!("{} 0", track.label());
        assert!(
            matches!(press_in_fixture(opening,&label),Action::Research(ResearchOrder::Library(t)) if t==track)
        );
    }
    assert!(matches!(
        press_in_fixture(opening, "+ Citizen"),
        Action::Session(Control::Economy(Directive::Training(
            _,
            QueueEdit::Recruit(UnitKind::Citizen)
        )))
    ));
}

#[test]
fn waiting_for_civic_offers_the_idle_settler_as_soon_as_the_scout_leaves() {
    fn preparing(ctrl: Controller) {
        use crate::match_state::{FieldOrder, MatchState};
        let mut game = MatchState::campaign(rise_core::sim::Chapter::Landfall, "Home");
        for track in [TechTrack::Science, TechTrack::Civic] {
            game.pending_commands
                .push(rise_core::Command::research(track));
        }
        game.field_order(FieldOrder::Explore);
        game.plan_solo();
        assert_eq!(game.hud().idle_citizens, 1);
        assert!(game.hud().catalog.explorer.is_none());
        ctrl.hud.set(game.hud());
        ctrl.screen.set(Screen::Playing);
    }
    let (mut core, view) = mount_at(Fixture::Setup(preparing), 1440., 900.);
    assert!(text_node(&view, "Prepare a settler").is_some());
    assert!(press(&mut core, &view, "Select builder  ›"));
    assert!(matches!(
        actions().try_recv(),
        Ok(Action::QuickSelect(QuickSelect::IdleCitizen))
    ));
}

fn finished_after_resync(ctrl: Controller) {
    use crate::match_state::MatchState;
    let mut game = MatchState::skirmish(
        37,
        "Home",
        crate::skirmish::SoloSetup::new(rise_core::Nation::Greece),
    );
    let mut world = game.world.clone();
    world.tick = rise_core::Tick(u64::from(TICKS_PER_SECOND) * 30);
    world.winner = Some(FactionId(1));
    game.resync_world(world);
    ctrl.hud.set(game.hud());
    ctrl.panel.set(crate::game::Panel::Standings);
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn a_final_update_without_recorded_turns_does_not_offer_a_broken_replay() {
    let (_, board) = mount_test_ui(Fixture::Setup(finished_after_resync));
    assert!(text_node(&board, "Defeat").is_some());
    assert!(text_node(&board, "Match history").is_some());
    assert!(text_node(&board, "Watch replay").is_none());
}

#[test]
fn personal_highs_open_the_first_matching_sample_of_the_right_graph() {
    for (width, height) in [(1440., 905.), (380., 740.)] {
        let (mut core, board) = mount_at(Fixture::Setup(finished_after_resync), width, height);
        assert!(press(&mut core, &board, "Peak land"));
        let history = changed_batch(&mut core);
        assert!(text_node(&history, "00:00  /  00:30").is_some());
        assert!(history.items.iter().any(|item|
            matches!(item,MountItem::Text{text,..} if text.text.starts_with("Peak ") && text.text.ends_with('%'))
        ));
    }
}

fn finished_with_partial_replay(ctrl: Controller) {
    use crate::{match_state::MatchState, skirmish::SoloSetup};
    use rise_core::{
        Tick,
        sim::{PRESTIGE_SECONDS, VictoryRule},
    };
    let mut setup = SoloSetup::new(rise_core::Nation::Greece);
    setup.settings.victory = VictoryRule::Prestige;
    let mut game = MatchState::skirmish(37, "Home", setup);
    let mut world = game.world.clone();
    world.tick = Tick(u64::from((PRESTIGE_SECONDS - 15) * TICKS_PER_SECOND));
    game.resync_world(world);
    for _ in 0..15 * TICKS_PER_SECOND {
        game.tick_solo();
    }
    ctrl.hud.set(game.hud());
    ctrl.panel.set(crate::game::Panel::Standings);
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn the_graph_links_to_recorded_turns_and_explains_gaps_before_resync() {
    let (mut core, board) = mount_test_ui(Fixture::Setup(finished_with_partial_replay));
    assert!(press(&mut core, &board, "Match history"));
    let mut end = changed_batch(&mut core);
    assert!(text_node(&end, "View in replay").is_some());
    let parents = |item: &MountItem| matches!(item, MountItem::Insert { .. });
    end.items.extend(board.items.into_iter().filter(parents));
    assert!(press(&mut core, &end, "Start"));
    let early = changed_batch(&mut core);
    assert!(text_node(&early, "Replay starts at 14:45").is_some());
    assert!(text_node(&early, "View in replay").is_none());
    assert!(press(&mut core, &end, "›"));
    let mut available = changed_batch(&mut core);
    available
        .items
        .extend(end.items.into_iter().filter(parents));
    assert!(press(&mut core, &available, "View in replay"));
    assert!(
        matches!(actions().try_recv().unwrap(), Action::Replay(crate::game::ReplayAction::OpenAt(t)) if t.0 == u64::from(885*TICKS_PER_SECOND))
    );
}

fn city_location(ctrl: Controller) {
    let mut game =
        crate::match_state::MatchState::campaign(rise_core::sim::Chapter::Landfall, "Home");
    game.world
        .factions
        .get_mut(&game.local_faction)
        .unwrap()
        .tech
        .civic = 1;
    let kind = BuildingKind::City;
    game.start_build(BuildChoice::Building(kind));
    game.focus_site(kind);
    ctrl.hud.set(game.hud());
    ctrl.screen.set(Screen::Playing);
}

#[test]
fn comparing_town_sites_keeps_the_cancel_action_and_only_moves_the_camera() {
    for (width, height) in [(1440., 905.), (844., 390.), (390., 750.), (320., 570.)] {
        let (mut core, field) = mount_at(Fixture::Setup(city_location), width, height);
        assert!(press(&mut core, &field, "Next site"));
        assert!(matches!(
            actions().try_recv(),
            Ok(Action::Camera(crate::game::CameraAction::FocusSite(
                BuildingKind::City
            )))
        ));
        assert!(actions().is_empty());
        let cancel = text_bounds(&field, "Cancel order");
        assert!(cancel.origin.x.0 + cancel.size.width.0 <= width);
        assert!(press(&mut core, &field, "Cancel order"));
    }
}

#[test]
fn construction_targeting_can_be_canceled_without_a_keyboard_at_any_width() {
    let fixture = Fixture::MilitaryPlacement(BuildingKind::Stable, Age::Classical, 1);
    for (w, h) in [
        (390., 840.),
        (844., 390.),
        (860., 600.),
        (1024., 768.),
        (1440., 900.),
    ] {
        let (mut core, batch) = mount_at(fixture, w, h);
        assert!(press(&mut core, &batch, "Cancel order"), "{w} × {h}");
        assert!(matches!(
            actions().try_recv(),
            Ok(Action::Tactical(crate::game::TacticalAction::Cancel))
        ));
    }
}

const TRADE_STATUS: &str =
    "Active   Roma ↔ Athens   ·   +7 Wealth / 30s   ·   Road open (+20% speed at home)";
const TRADE_OFFER: &str = "Alexandria ↔ Kyoto   ·   +13 Wealth / 30s   ·   +40 on first deliveries   ·   Opens road on return (+20% speed at home)";

fn trade_proposal(ctrl: Controller) {
    use rise_render::{MapMode, overview::RouteMap};
    let plan = rise_core::sim::RouteOrder {
        carrier: EntityId(45),
        origin: EntityId(1),
        destination: EntityId(2),
    };
    setup_research(ctrl);
    ctrl.panel.set(crate::game::Panel::Battlefield);
    ctrl.hud.update(|hud| {
        hud.map = MapMode::Trade(RouteMap::Review(plan));
        hud.shipping = Some(crate::match_state::routes::Shipping {
            label: "Caravan 1 / 2".into(),
            neighbors: Some((EntityId(52), EntityId(52))),
            status: TRADE_STATUS.into(),
            instruction: TRADE_OFFER.into(),
            confirm: Some(plan),
        });
    });
}

#[test]
fn long_trade_quotes_and_both_actions_stay_visible_in_portrait_and_landscape() {
    for (w, h) in [
        (320., 440.),
        (390., 844.),
        (500., 705.),
        (667., 375.),
        (844., 390.),
        (1440., 905.),
    ] {
        let (mut core, batch) = mount_at(Fixture::Setup(trade_proposal), w, h);
        for label in [TRADE_STATUS, TRADE_OFFER, "Set route", "Reset"] {
            let bounds = text_bounds(&batch, label);
            let left = bounds.origin.x.0;
            let right = left + bounds.size.width.0;
            let bottom = bounds.origin.y.0 + bounds.size.height.0;
            assert!(
                left >= 0. && right <= w && bottom < h,
                "{label} at {left}..{right}, bottom {bottom} on {w}×{h}"
            );
        }
        assert!(press(&mut core, &batch, "Set route"));
        assert!(matches!(
            actions().try_recv(),
            Ok(Action::Tactical(crate::game::TacticalAction::Trade(
                crate::game::TradeAction::Route(_)
            )))
        ));
    }
}
