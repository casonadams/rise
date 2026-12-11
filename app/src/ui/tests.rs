use std::cell::RefCell;

use async_channel::Receiver;
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountBatch, MountItem, NodeId, Points, Size,
    element::Root, prelude::*,
};
use rise_core::{BuildingKind, FactionId, TechTrack};
use rise_net::{PlayerId, RoomCode, SeatInfo, SeatKind};

use crate::game::{Action, Controller, Screen};
use crate::match_state::HudState;

#[derive(Clone, Copy)]
enum Fixture {
    Home,
    HostLobby,
    GuestLobby,
    SelectedLibrary,
}

thread_local! {
    static FIXTURE: std::cell::Cell<Fixture> = const { std::cell::Cell::new(Fixture::Home) };
    static TEST_ACTIONS: RefCell<Option<Receiver<Action>>> = const { RefCell::new(None) };
}

#[component]
fn TestHarness() -> impl IntoElement {
    let (ctrl, actions) = Controller::for_ui_test();
    TEST_ACTIONS.with(|state| *state.borrow_mut() = Some(actions));
    match FIXTURE.with(std::cell::Cell::get) {
        Fixture::Home => {}
        Fixture::SelectedLibrary => {
            ctrl.hud.set(HudState {
                selected_building: Some(BuildingKind::Library),
                selected_count: 1,
                selected_label: "Library".into(),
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
            ctrl.is_host.set(matches!(
                FIXTURE.with(std::cell::Cell::get),
                Fixture::HostLobby
            ));
            ctrl.screen.set(Screen::Lobby);
        }
    }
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
        Action::Research(TechTrack::Civic)
    ));
}
