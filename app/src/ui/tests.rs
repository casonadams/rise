use std::cell::RefCell;

use async_channel::Receiver;
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId, Points, Size,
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
enum Fixture {
    Home,
    HostLobby,
    GuestLobby,
    SelectedLibrary,
    SelectedCitizen,
    Income,
    SelectedWatchtower(AllegianceStatus),
    MilitaryPlacement(BuildingKind, Age, u8),
    MilitaryProducer(BuildingKind),
}

thread_local! {
    static FIXTURE: std::cell::Cell<Fixture> = const { std::cell::Cell::new(Fixture::Home) };
    static TEST_ACTIONS: RefCell<Option<Receiver<Action>>> = const { RefCell::new(None) };
}

#[component]
fn TestHarness() -> impl IntoElement {
    let (ctrl, actions) = Controller::for_ui_test();
    TEST_ACTIONS.with(|state| *state.borrow_mut() = Some(actions));
    configure_fixture(ctrl, FIXTURE.with(std::cell::Cell::get));
    view().child(super::root(ctrl)).child(
        view()
            .on_press(move || {
                ctrl.seats.set(vec![
                    SeatInfo {
                        faction: FactionId(0),
                        name: "Offline".into(),
                        kind: SeatKind::Human {
                            player: PlayerId([2; 32]),
                            connected: false,
                        },
                    },
                    SeatInfo {
                        faction: FactionId(1),
                        name: "AI".into(),
                        kind: SeatKind::Ai,
                    },
                ]);
            })
            .child(text("Update Seats")),
    )
}

fn configure_fixture(ctrl: Controller, fixture: Fixture) {
    match fixture {
        Fixture::Home => {}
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
        Fixture::SelectedWatchtower(allegiance) => {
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
        Fixture::HostLobby | Fixture::GuestLobby => {
            ctrl.room_code
                .set(Some(RoomCode::parse("ABC234").expect("valid room code")));
            ctrl.seats.set(vec![SeatInfo {
                faction: FactionId(0),
                name: "Rome".into(),
                kind: SeatKind::Human {
                    player: PlayerId([1; 32]),
                    connected: true,
                },
            }]);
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
            limit,
            capped,
        };
    }
    hud
}

fn mount_test_ui(fixture: Fixture) -> (Core<ApproxTextEngine>, MountBatch) {
    FIXTURE.with(|mode| mode.set(fixture));
    let mut core = Core::new(ApproxTextEngine, Size::new(Points(900.0), Points(700.0)));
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

fn text_node(batch: &MountBatch, label: &str) -> Option<NodeId> {
    batch.items.iter().find_map(|item| {
        if let MountItem::Text { id, text, .. } = item
            && &*text.text == label
        {
            Some(*id)
        } else {
            None
        }
    })
}

fn press(core: &mut Core<ApproxTextEngine>, batch: &MountBatch, label: &str) -> bool {
    let Some(mut node) = text_node(batch, label) else {
        return false;
    };
    while !core.listens(node, EventKind::Press) {
        let parent = batch.items.iter().find_map(|item| {
            if let MountItem::Insert { parent, child, .. } = item
                && *child == node
            {
                Some(*parent)
            } else {
                None
            }
        });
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
fn mounted_home_button_dispatches_host_action() {
    assert!(matches!(
        press_in_fixture(Fixture::Home, "Host Online"),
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
fn selecting_a_citizen_opens_the_build_palette() {
    for (label, building) in [
        ("Farm", BuildingKind::Farm),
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
    assert!(matches!(
        press_in_fixture(Fixture::SelectedCitizen, "Idle Citizens  .  2"),
        Action::QuickSelect(QuickSelect::IdleCitizen)
    ));
}
