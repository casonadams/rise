mod adviser;
mod cards;
pub(super) use cards::price_label;
mod cities;
mod coach;
mod council;
mod diplomacy;
mod district;
mod dock;
mod economy;
mod history;
mod ledger;
mod maneuvers;
mod menu;
mod mission;
mod production;
mod queues;
pub(super) mod replay;
mod requests;
mod research;
mod shortcuts;
mod standings;
mod strategy;
mod wonders;
use economy::top_bar;
use nsh_core::prelude::*;
use rise_core::sim::{AllegianceStatus, IncomeReading};
use rise_core::{Age, BuildingKind, ResearchOrder, ResearchProject, TICKS_PER_SECOND};
use rise_render::SelectRect;

use crate::game::{Action, CameraAction, Control, Controller, GroupAction, Panel, TacticalAction};
use crate::match_state::{
    BuildChoice, ClickKind, CombatControls, CommandMode, HudState, MarchInput, QuickSelect,
    TowerResearch,
};
use crate::ui::style::{TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, pressable};

const HUD_PANEL: u32 = crate::ui::style::BG_PAGE;
const HUD_CONTROL: u32 = crate::ui::style::BG_SECONDARY;
const HUD_EDGE: u32 = crate::ui::style::EDGE;
const HUD_GOLD: u32 = TEXT_GOLD;
const HUD_CAPPED: u32 = 0xf87171;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deck {
    Find,
    Orders,
    Build,
    Research,
    Wonders,
}

pub(crate) fn screen(ctrl: Controller) -> impl IntoElement {
    let deck = signal(None);
    let assigning = signal(false);
    let expanded = computed(move || ctrl.hud.with(|h| h.map.expanded()));
    view()
        .flex_1()
        .child(top_bar(ctrl))
        .child(
            view()
                .flex_1()
                .child(battlefield(ctrl, deck, assigning))
                .child(when(move || !expanded.get(), move || warning(ctrl)))
                .child(when(
                    move || !expanded.get(),
                    move || coach::tracker(ctrl, deck),
                ))
                .child(when(
                    move || !expanded.get(),
                    move || bulletins(ctrl, deck, assigning),
                )),
        )
        .child(when(
            move || !expanded.get(),
            move || bottom_bar(ctrl, deck, assigning),
        ))
        .child(when(move || expanded.get(), move || strategy::tools(ctrl)))
        .child(menu::layer(ctrl))
}

fn bulletins(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let messages = computed(move || ctrl.hud.with(|h| h.bulletins.clone()));
    dynamic(move || {
        let mut stack = view()
            .absolute()
            .left(px(10.))
            .top(|| px(if window().width.0 < 700. { 54. } else { 10. }))
            .gap_1()
            .items_start()
            .pointer_events(PointerEvents::BoxNone);
        stack = stack
            .child(diplomacy::invitation(ctrl))
            .child(requests::notice(ctrl));
        for message in messages.get() {
            if let Some(goal) = message.goal() {
                stack = stack.child(progress_card(
                    ctrl,
                    Panel::Standings,
                    standings::goal_icon(goal),
                    message.title,
                    "Review your progress in Goals".into(),
                ));
                continue;
            }
            if let Some(goal) = message.discovery() {
                stack = stack.child(research::completed(ctrl, goal, message.title));
                continue;
            }
            let mut row = view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .border_l_1()
                .border_color(rgb(HUD_GOLD))
                .rounded_sm()
                .bg(rgba(0x0a2527ea))
                .child(text("✓").text_color(rgb(0x96efbb)))
                .child(text(message.title).text_sm().text_color(rgb(TEXT_MAIN)));
            if let Some(id) = message.target {
                row = row
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(HUD_CONTROL)))
                    .child(text("›").text_color(rgb(TEXT_GOLD)))
                    .on_press(move || {
                        assigning.set(false);
                        deck.set(None);
                        ctrl.dispatch(Action::QuickSelect(QuickSelect::Entity(id)));
                    });
            } else {
                row = row.pointer_events(PointerEvents::None);
            }
            stack = stack.child(row);
        }
        stack
    })
}

fn progress_card(
    ctrl: Controller,
    panel: Panel,
    icon: rise_render::art::Sprite,
    title: String,
    summary: String,
) -> View {
    view()
        .max_w(|| px((window().width.0 - 28.).clamp(210., 365.)))
        .flex_row()
        .gap_2()
        .items_center()
        .bg(rgba(0x082825eb))
        .rounded_sm()
        .border_l_1()
        .border_color(rgb(TEXT_GOLD))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(HUD_CONTROL)))
        .on_press(move || ctrl.dispatch(Action::Session(Control::Panel(panel))))
        .px_2()
        .py_1()
        .child(crate::ui::style::sprite(icon, 40.))
        .child(
            view()
                .flex_shrink(1.)
                .gap_1()
                .child(text(title).text_sm().text_color(rgb(TEXT_GOLD)))
                .child(text(summary).text_xs().text_color(rgb(TEXT_MAIN))),
        )
        .child(text("›").text_color(rgb(0x9ce8c5)))
}

fn warning(ctrl: Controller) -> impl IntoElement {
    let alert = computed(move || ctrl.hud.with(|h| h.standings.alert.map(|a| a.message)));
    when(
        move || alert.get().is_some(),
        move || {
            view()
                .absolute()
                .top(px(10.))
                .right(px(12.))
                .px_3()
                .py_2()
                .bg(rgba(0x521f18ed))
                .border_1()
                .border_color(rgb(0xf19b69))
                .rounded_sm()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x783022)))
                .on_press(move || ctrl.dispatch(Action::Camera(CameraAction::FocusAlert)))
                .child(
                    text(move || format!("⚑   {}     F  ›", alert.get().unwrap_or_default()))
                        .text_sm()
                        .text_color(rgb(TEXT_MAIN)),
                )
        },
    )
}

fn counted(n: usize, singular: &str, plural: &str) -> String {
    let noun = if n == 1 { singular } else { plural };
    format!("{n} {noun}")
}

fn meter(reading: impl Fn() -> (i32, i32, u32) + Copy + 'static) -> View {
    view().h(px(3.)).rounded_full().bg(rgb(0x29454a)).child(
        view()
            .h_full()
            .rounded_full()
            .w(move || {
                let (value, limit, _) = reading();
                relative((value as f32 / limit.max(1) as f32).clamp(0., 1.))
            })
            .bg(move || rgb(reading().2)),
    )
}

fn hud_button(label: Text, active: bool, on_press: impl Fn() + 'static) -> impl IntoElement {
    let surface = view()
        .px_2()
        .py_1()
        .rounded_sm()
        .border_1()
        .border_color(rgb(if active { HUD_GOLD } else { HUD_EDGE }))
        .bg(rgb(if active { HUD_GOLD } else { HUD_CONTROL }));
    pressable(
        surface,
        label.text_center(),
        if active { HUD_PANEL } else { TEXT_MAIN },
        on_press,
    )
}

fn age_button_label(hud: &HudState) -> String {
    let Some(next) = hud.age.next() else {
        return "Final Age".into();
    };
    next.label().into()
}

fn research_status(hud: &HudState, project: ResearchProject) -> Option<String> {
    hud.research
        .iter()
        .find(|(queued, _)| *queued == project)
        .map(|(_, ticks)| match ticks {
            Some(ticks) => format!("{}s", ticks.div_ceil(TICKS_PER_SECOND)),
            None => "Queued".into(),
        })
}

fn allegiance_label(tower: TowerResearch) -> String {
    match tower.allegiance {
        AllegianceStatus::Available => format!(
            "Research Allegiance ({} metal, {} wealth)",
            tower.cost.metal, tower.cost.wealth
        ),
        AllegianceStatus::Researching(ticks) => {
            format!("Allegiance research: {}s", ticks.div_ceil(TICKS_PER_SECOND))
        }
        AllegianceStatus::Complete => format!(
            "Allegiance complete: {} HP attrition per pulse",
            tower.damage
        ),
    }
}

fn income_label(income: IncomeReading) -> String {
    match income.limit {
        Some(limit) if income.capped => format!("+{}/{limit} CAPPED", income.earned),
        Some(limit) => format!("+{}/{limit}", income.earned),
        None => format!("+{} uncapped", income.earned),
    }
}

fn viewport(ctrl: Controller) -> NativeView {
    native("rise.viewport")
        .key("battlefield")
        .prop("inspection", move || ctrl.hud.with(inspection))
        .prop("audio", move || ctrl.soundtrack())
        .prop("targeting", move || {
            nsh_core::JsonValue::Bool(ctrl.hud.with(|h| h.command_mode != CommandMode::Select))
        })
        .prop("panning", move || {
            ctrl.options.get().panning(ctrl.hud.with(|h| h.map))
        })
        .prop("active", move || {
            nsh_core::JsonValue::Bool(ctrl.panel.get() == Panel::Battlefield)
        })
        .flex_1()
}

fn battlefield(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    viewport(ctrl).on_native_event(move |e: &NativeEvent| match &*e.name {
        "click" => {
            let (x, y) = cursor(e);
            let Some(kind) = click_kind(e) else {
                return;
            };
            if kind != ClickKind::Order {
                assigning.set(false);
                deck.set(None);
            }
            ctrl.dispatch(Action::Click { x, y, kind });
        }
        "hover" => hover(ctrl, e),
        "box_select" => {
            assigning.set(false);
            deck.set(None);
            ctrl.dispatch(Action::BoxSelect(parse_rect(e)));
        }
        "cancel" => escape(ctrl, deck, assigning),
        "alert" => ctrl.dispatch(Action::Camera(CameraAction::FocusAlert)),
        "pause" => ctrl.dispatch(Action::Session(Control::Pause)),
        "fullscreen_blocked" => ctrl
            .notice
            .set(Some("Full screen blocked. Try the browser menu.".into())),
        "labels" => strategy::labels(ctrl),
        "speed" => ctrl.dispatch(Action::Session(Control::Speed)),
        "assign_group" | "recall_group" => group_key(ctrl, deck, assigning, e),
        "start_attack" => arm_attack(ctrl, deck),
        "order_key" => {
            let Some(key) = e.data["key"].as_str() else {
                return;
            };
            if let Some(target) = shortcuts::target(key) {
                assigning.set(false);
                quick_select(ctrl, deck, target);
            } else {
                strategy::shortcut(ctrl, key);
            }
        }
        _ => camera_event(ctrl, e),
    })
}

fn click_kind(e: &NativeEvent) -> Option<ClickKind> {
    Some(match e.data["kind"].as_str()? {
        "toggle" => ClickKind::Toggle,
        "similar" => ClickKind::Similar,
        "order" => ClickKind::Order,
        "waypoint" => ClickKind::Waypoint,
        "select" => ClickKind::Select,
        _ => return None,
    })
}

fn cursor(e: &NativeEvent) -> (f32, f32) {
    (
        e.data["x"].as_f64().unwrap_or(0.) as f32,
        e.data["y"].as_f64().unwrap_or(0.) as f32,
    )
}

fn camera_event(ctrl: Controller, e: &NativeEvent) {
    let dx = e.data["dx"].as_f64().unwrap_or(0.) as f32;
    let dy = e.data["dy"].as_f64().unwrap_or(0.) as f32;
    let action = match &*e.name {
        "face" => CameraAction::Face(parse_rect(e), order_queueing(e)),
        "deploy" => {
            ctrl.dispatch(Action::Tactical(TacticalAction::March(MarchInput::Deploy(
                parse_rect(e),
                order_queueing(e),
            ))));
            return;
        }
        "pan" => CameraAction::Pan { dx, dy },
        "drag" => CameraAction::Drag {
            rect: parse_rect(e),
            dx,
            dy,
        },
        "box_preview" => CameraAction::Preview(parse_rect(e)),
        "clear_drag" => CameraAction::ClearDrag,
        "zoom" => CameraAction::Zoom {
            cursor: cursor(e),
            delta: e.data["delta"].as_f64().unwrap_or(0.) as f32,
        },
        "pinch" => CameraAction::Pinch {
            cursor: cursor(e),
            factor: e.data["factor"].as_f64().unwrap_or(1.) as f32,
        },
        _ => return,
    };
    ctrl.dispatch(Action::Camera(action));
}

fn inspection(hud: &HudState) -> nsh_core::JsonValue {
    use crate::match_state::Pointer;
    use nsh_core::JsonValue;
    let Some(card) = hud.inspection.as_ref() else {
        return JsonValue::Null;
    };
    let cursor = match card.pointer {
        Pointer::Select => "pointer",
        Pointer::Target => "crosshair",
        Pointer::Build => "copy",
        Pointer::Blocked => "not-allowed",
    };
    JsonValue::Array(vec![
        JsonValue::String(cursor.into()),
        JsonValue::String(card.title.clone()),
        JsonValue::String(card.detail.clone()),
        JsonValue::String(card.hint.clone()),
    ])
}

fn hover(ctrl: Controller, e: &NativeEvent) {
    if let (Some(x), Some(y)) = (e.data["x"].as_f64(), e.data["y"].as_f64()) {
        ctrl.dispatch(Action::Hover {
            x: x as f32,
            y: y as f32,
        });
    } else {
        ctrl.dispatch(Action::Camera(CameraAction::ClearHover));
    }
}

fn escape(ctrl: Controller, deck: Signal<Option<Deck>>, assigning: Signal<bool>) {
    let action = if ctrl.panel.get() != Panel::Battlefield {
        Action::Session(Control::Panel(Panel::Battlefield))
    } else if ctrl.hud.with(|h| h.map.expanded()) {
        Action::Camera(CameraAction::Map(rise_render::MapMode::Inset))
    } else if deck.get().is_some()
        || assigning.get()
        || ctrl.hud.with(|h| h.command_mode != CommandMode::Select)
    {
        Action::Tactical(TacticalAction::Cancel)
    } else {
        Action::Session(Control::Panel(Panel::Menu))
    };
    deck.set(None);
    assigning.set(false);
    ctrl.dispatch(action);
}

fn group_key(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
    e: &NativeEvent,
) {
    let Some(slot) = e.data["slot"].as_u64().filter(|&slot| slot < 10) else {
        return;
    };
    let group = if &*e.name == "assign_group" {
        GroupAction::Assign(slot as usize)
    } else {
        GroupAction::Recall(slot as usize)
    };
    use_group(ctrl, deck, assigning, group);
}

fn use_group(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
    group: GroupAction,
) {
    assigning.set(false);
    if matches!(group, GroupAction::Recall(_)) {
        deck.set(None);
    }
    ctrl.dispatch(Action::Tactical(TacticalAction::Group(group)));
}

fn order_queueing(e: &NativeEvent) -> rise_core::sim::Queueing {
    if e.data["append"].as_bool() == Some(true) {
        rise_core::sim::Queueing::Append
    } else {
        rise_core::sim::Queueing::Replace
    }
}

fn parse_rect(e: &NativeEvent) -> SelectRect {
    SelectRect {
        x0: e.data["x0"].as_f64().unwrap_or(0.0) as f32,
        y0: e.data["y0"].as_f64().unwrap_or(0.0) as f32,
        x1: e.data["x1"].as_f64().unwrap_or(0.0) as f32,
        y1: e.data["y1"].as_f64().unwrap_or(0.0) as f32,
    }
}

fn quick_select(ctrl: Controller, deck: Signal<Option<Deck>>, target: QuickSelect) {
    deck.set(None);
    ctrl.dispatch(Action::QuickSelect(target));
}

fn idle_button(ctrl: Controller, deck: Signal<Option<Deck>>) -> impl IntoElement {
    hud_button(
        text(move || {
            ctrl.hud.with(|h| {
                if compact() {
                    format!("Idle {}", h.idle_citizens)
                } else {
                    format!("Idle Citizens  .  {}", h.idle_citizens)
                }
            })
        }),
        false,
        move || quick_select(ctrl, deck, QuickSelect::IdleCitizen),
    )
}

fn group_controls(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let groups = computed(move || ctrl.hud.with(|h| h.group_sizes));
    let can_assign = computed(move || {
        ctrl.hud
            .with(|h| h.selected_count != 0 && h.selected_building.is_none())
    });
    dynamic(move || {
        let assigning_group = can_assign.get() && assigning.get();
        let mut row = view()
            .flex_row()
            .max_w(|| px((window().width.0 - 24.).max(0.)))
            .flex_wrap()
            .items_center()
            .gap_1();
        if can_assign.get() {
            let label = if assigning_group {
                "Cancel Set Group"
            } else {
                "Set Group"
            };
            row = row.child(hud_button(text(label), assigning_group, move || {
                assigning.set(!assigning_group);
            }));
        }
        for (slot, count) in groups.get().into_iter().enumerate() {
            if assigning_group || count != 0 {
                let label = if assigning_group {
                    slot.to_string()
                } else {
                    format!("{slot}  ·  {count}")
                };
                row = row.child(hud_button(text(label), false, move || {
                    let group = if assigning_group {
                        GroupAction::Assign(slot)
                    } else {
                        GroupAction::Recall(slot)
                    };
                    use_group(ctrl, deck, assigning, group);
                }));
            }
        }
        row
    })
}

fn arm_attack(ctrl: Controller, deck: Signal<Option<Deck>>) {
    deck.set(None);
    ctrl.dispatch(Action::Tactical(TacticalAction::March(MarchInput::Attack)));
}

fn bottom_bar(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let playing = computed(move || {
        ctrl.hud
            .with(|h| h.winner.is_none() && !h.standings.defeated)
    });
    let timeline = computed(move || {
        ctrl.hud
            .with(|h| (h.cities, h.tick / u64::from(TICKS_PER_SECOND), h.attrition))
    });
    view()
        .gap_1()
        .px_3()
        .py_1()
        .border_t_1()
        .border_color(rgb(0xa78951))
        .bg(rgb(HUD_PANEL))
        .child(native("rise.panel").absolute().inset_0())
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(move || {
                        ctrl.hint
                            .get()
                            .or_else(|| ctrl.notice.get())
                            .unwrap_or_else(|| ctrl.hud.with(field_status))
                    })
                    .max_w(|| px((window().width.0 - 24.).max(1.)))
                    .text_size(|| px(if compact() { 12. } else { 14. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(HUD_GOLD)),
                )
                .child(when(
                    move || playing.get(),
                    move || queues::strip(ctrl, deck, assigning),
                ))
                .child(
                    text(move || {
                        let (cities, seconds, attrition) = timeline.get();
                        timeline_label(cities, seconds, attrition)
                    })
                    .text_xs()
                    .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(capital_alerts(ctrl))
        .child(mission(ctrl))
        .child(when(
            move || playing.get(),
            move || controls(ctrl, deck, assigning),
        ))
}

fn compact() -> bool {
    window().width.0 < 860.
}

fn controls(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    let targeting = computed(move || ctrl.hud.with(|h| h.command_mode != CommandMode::Select));
    dynamic(move || {
        if compact() && targeting.get() {
            return view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(strategy::toggle(ctrl))
                .child(cancel_order(ctrl, deck, assigning));
        }
        let shortcuts = if compact() {
            compact_buttons(ctrl, deck)
        } else {
            let action = if targeting.get() {
                cancel_order(ctrl, deck, assigning).into_element()
            } else {
                group_controls(ctrl, deck, assigning).into_element()
            };
            shortcut_rows(ctrl, deck, action)
        };
        view()
            .gap_1()
            .child(shortcuts)
            .child(dock::dock(ctrl, deck, assigning))
    })
}

fn shortcut_rows(ctrl: Controller, deck: Signal<Option<Deck>>, action: impl IntoElement) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(shortcuts::strip(ctrl, deck))
        .child(action)
}

fn site_navigation(ctrl: Controller) -> impl IntoElement {
    let target = computed(move || {
        ctrl.hud.with(|h| {
            let CommandMode::Place(BuildChoice::Building(kind)) = h.command_mode else {
                return None;
            };
            if kind == BuildingKind::City && h.cities.0 >= h.cities.1 {
                return None;
            }
            (rise_render::suggests_sites_for(kind) && kind.unlocked(h.age, h.tech)).then_some(kind)
        })
    });
    dynamic(move || {
        let Some(kind) = target.get() else {
            return view().into_element();
        };
        hud_button(text("Next site"), false, move || {
            ctrl.dispatch(Action::Camera(CameraAction::FocusSite(kind)));
        })
        .into_element()
    })
}

fn cancel_order(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    assigning: Signal<bool>,
) -> impl IntoElement {
    view()
        .flex_row()
        .gap_1()
        .child(site_navigation(ctrl))
        .child(hud_button(text("Cancel order"), true, move || {
            deck.set(None);
            assigning.set(false);
            ctrl.dispatch(Action::Tactical(TacticalAction::Cancel));
        }))
}

fn compact_buttons(ctrl: Controller, deck: Signal<Option<Deck>>) -> View {
    let find = deck.get() == Some(Deck::Find);
    let mut row = view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_1()
        .child(strategy::toggle(ctrl));
    for (title, target) in [
        ("City", QuickSelect::Building(BuildingKind::City)),
        ("Army", QuickSelect::Army),
    ] {
        row = row.child(hud_button(text(title), false, move || {
            quick_select(ctrl, deck, target)
        }));
    }
    row = row.child(idle_button(ctrl, deck));
    if window().width.0 >= 380. {
        row = row.child(hud_button(text("Library"), false, move || {
            quick_select(ctrl, deck, QuickSelect::Building(BuildingKind::Library))
        }));
    }
    if window().width.0 >= 490. {
        row = row.child(council::shortcut(ctrl));
    }
    row.child(hud_button(
        text(if find { "Back" } else { "Find" }),
        find,
        move || {
            deck.set((!find).then_some(Deck::Find));
        },
    ))
}

fn timeline_label(
    (cities, limit): (usize, usize),
    seconds: u64,
    attrition: crate::match_state::AttritionCounts,
) -> String {
    use std::fmt::Write;
    let mut label = format!("Cities {cities}/{limit}  |  {}", super::clock(seconds));
    if attrition.exposed > 0 || attrition.supplied > 0 {
        let _ = write!(
            label,
            "  |  Attrition: {} exposed / {} supplied",
            attrition.exposed, attrition.supplied
        );
    }
    label
}

fn mission(ctrl: Controller) -> impl IntoElement {
    let label = computed(move || {
        ctrl.hud.with(|h| {
            if h.standings.defeated || h.winner.is_some() {
                return None;
            }
            let chapter = h.standings.chapter?;
            let title = crate::campaign::Brief::for_chapter(chapter).title;
            let current = h
                .standings
                .objectives
                .iter()
                .find(|p| !p.complete())
                .copied();
            let detail =
                current.map_or_else(|| "Win the match".into(), crate::campaign::progress_label);
            Some(format!("{title}   ·   {detail}    ›"))
        })
    });
    when(
        move || label.get().is_some(),
        move || {
            view().flex_row().child(
                view()
                    .cursor_pointer()
                    .on_press(move || {
                        ctrl.dispatch(Action::Session(Control::Panel(Panel::Standings)))
                    })
                    .child(
                        text(move || label.get().unwrap_or_default())
                            .text_sm()
                            .text_color(rgb(0x96dcb9)),
                    ),
            )
        },
    )
}

fn capital_alerts(ctrl: Controller) -> impl IntoElement {
    let alerts = computed(move || {
        ctrl.hud.with(|h| {
            if h.winner.is_some() {
                return String::new();
            }
            h.capital_notices
                .iter()
                .cloned()
                .chain(h.standings.countdowns())
                .take(3)
                .collect::<Vec<_>>()
                .join("   |   ")
        })
    });
    when(
        move || !alerts.get().is_empty(),
        move || {
            text(move || alerts.get())
                .text_sm()
                .text_color(rgb(HUD_GOLD))
        },
    )
}

fn order_prompt(h: &HudState) -> Option<String> {
    match h.command_mode {
        CommandMode::Select => None,
        CommandMode::Waypoint => Some("Choose a route stop on the map. Esc cancels.".into()),
        CommandMode::Attack => {
            Some("Click an enemy to focus fire or the ground to attack-move. Esc cancels.".into())
        }
        CommandMode::Target(goal) => Some(maneuvers::prompt(goal)),
        CommandMode::Flight(service) => Some(crate::match_state::aviation::prompt(service).into()),
        CommandMode::Rally => Some(production::rally_prompt(h.selected_building).into()),
        CommandMode::Garrison => {
            Some("Choose a friendly city with shelter space. Esc cancels.".into())
        }
        CommandMode::Place(choice) => Some(placement_label(choice, h)),
    }
}

fn field_status(h: &HudState) -> String {
    if let Some(winner) = &h.winner {
        return format!(
            "{}  ·  {winner} won",
            if h.player_won { "Victory" } else { "Defeat" }
        );
    }
    if h.standings.defeated {
        return "Your capital fell. Spectating the remaining nations.".into();
    }
    if let Some(help) = order_prompt(h) {
        return help;
    }
    if let Some(notice) = &h.city_notice {
        return notice.clone();
    }
    if let Some(district) = &h.district {
        return format!("{}  ·  {district}", h.selected_label);
    }
    if h.hovered_rare.is_some() {
        return rare_status(h);
    }
    if let Some((unit, ticks, count)) = h.production {
        return format!(
            "{}  |  Training {}: {}s  |  {} in queue",
            h.selected_label,
            unit.era_label(h.age),
            u32::from(ticks).div_ceil(TICKS_PER_SECOND),
            count
        );
    }
    dock::selection_title(h)
}

fn rare_status(hud: &HudState) -> String {
    if let Some(kind) = hud.hovered_rare {
        let spec = kind.spec();
        return format!(
            "{}  ·  Send a Merchant by right-clicking the goods  ·  {}",
            spec.label,
            spec.discount.label()
        );
    }
    if hud.connected_rares.is_empty() {
        return "Select a Merchant, then right-click a rare trade good".into();
    }
    let names: Vec<_> = hud
        .connected_rares
        .iter()
        .map(|kind| kind.spec().label)
        .collect();
    format!("Connected: {}", names.join(", "))
}

fn wonder_placement(kind: rise_core::WonderKind, hud: &HudState) -> String {
    let spec = kind.spec();
    let name = spec.label;
    let gallery = &hud.catalog.wonders;
    if let Some(owner) = gallery.builder(kind) {
        return format!("{name} already built by {owner}");
    }
    if spec.patronage.is_some()
        && let Some(bid) = gallery.ours()
    {
        return format!(
            "{} in progress  ·  {}s left",
            bid.kind.spec().label,
            bid.seconds
        );
    }
    if hud.age < spec.min_age {
        return format!("{name} requires {}", spec.min_age.label());
    }
    if !hud.resources.can_afford(spec.cost) {
        return format!("{name} requires {}", price_label(spec.cost));
    }
    if let Some(estimate) = gallery.forecast(kind) {
        return format!(
            "Place {name} near a secure city  ·  {} sponsors  ·  {}s  ·  Esc to cancel",
            estimate.sponsors, estimate.seconds
        );
    }
    format!(
        "Place {name} within your borders  ·  {} wonder points  ·  Esc to cancel",
        spec.points
    )
}

fn placement_label(choice: BuildChoice, hud: &HudState) -> String {
    let label = choice.label();
    let kind = choice.building_kind();
    if let BuildChoice::Wonder(wonder) = choice {
        return wonder_placement(wonder, hud);
    }
    if let Some(req) = kind.requirement()
        && !req.met(hud.age, hud.tech)
    {
        if req.age == Age::Ancient {
            return format!("{label} requires {} {}", req.track.label(), req.level);
        }
        return format!(
            "{label} requires {} and {} {}",
            req.age.label(),
            req.track.label(),
            req.level
        );
    }
    let price = hud.catalog.price(choice);
    if let Some(card) = &hud.inspection
        && card.pointer == crate::match_state::Pointer::Blocked
    {
        return format!("{label}  ·  {}", card.detail);
    }
    if kind == BuildingKind::Mine {
        return format!(
            "Mine  ·  Highlighted hills cost {} Timber  ·  Other sites cost {} Timber",
            hud.catalog.hill_mine_cost.timber, price.timber
        );
    }
    if !hud.resources.can_afford(price) {
        return format!("{label} requires {}", price_label(price));
    }
    if kind == BuildingKind::City && hud.cities.0 >= hud.cities.1 {
        "City limit reached: research Civic".into()
    } else if kind.requires_builder()
        && hud.selection.available_builders == 0
        && hud.idle_citizens == 0
    {
        format!("{label}  ·  No idle citizen. Select a worker to build.")
    } else {
        site_hint(kind, hud, label)
    }
}

fn site_hint(kind: BuildingKind, hud: &HudState, label: &str) -> String {
    if matches!(kind, BuildingKind::City | BuildingKind::Fort)
        && let Some(card) = &hud.inspection
        && card.pointer == crate::match_state::Pointer::Build
    {
        return format!("{label}  ·  {}", card.hint);
    }
    if kind.requires_builder() && hud.selection.available_builders == 0 {
        return format!("{label}  ·  The nearest idle citizen will build here");
    }
    if kind == BuildingKind::City {
        return "City  ·  Scout for open ground. Gold shows known neutral land in reach.".into();
    }
    if kind == BuildingKind::Harbor {
        "Harbor  ·  Choose a shore tile in your territory, directly beside water".into()
    } else if kind == BuildingKind::Fort {
        format!(
            "Fort  ·  Build inside your border or within {} tiles of it on neutral land",
            rise_core::sim::FRONTIER_REACH
        )
    } else if kind == BuildingKind::OilWell {
        "Oil Well  ·  Choose an untapped oil field in your territory".into()
    } else if let Some(district) = &hud.district {
        district.clone()
    } else if kind.requires_builder() {
        format!("Placing {label}  ·  Green sites are valid. Esc cancels.")
    } else {
        format!("Placing: {label} (click in borders, Esc to cancel)")
    }
}

fn contextual_deck(hud: &HudState) -> Deck {
    if hud.can_build && hud.selection.members.len() <= 1 {
        Deck::Build
    } else if hud.selected_building == Some(BuildingKind::Library) {
        Deck::Research
    } else {
        Deck::Orders
    }
}

fn tower_research_controls(ctrl: Controller) -> impl IntoElement {
    when(
        move || ctrl.hud.with(|h| h.tower_research.is_some()),
        move || {
            dynamic(move || {
                let Some(research) = ctrl.hud.with(|h| h.tower_research) else {
                    return text("").into_element();
                };
                let label = text(allegiance_label(research));
                match research.allegiance {
                    AllegianceStatus::Available => hud_button(label, false, move || {
                        ctrl.dispatch(Action::Research(ResearchOrder::Allegiance {
                            tower: research.tower,
                        }))
                    })
                    .into_element(),
                    AllegianceStatus::Researching(_) | AllegianceStatus::Complete => {
                        label.text_xs().text_color(rgb(TEXT_MUTED)).into_element()
                    }
                }
            })
        },
    )
}

fn garrison_controls(ctrl: Controller) -> impl IntoElement {
    let shelter = computed(move || ctrl.hud.with(|h| (h.garrison, h.local_workers)));
    dynamic(move || {
        let (Some(status), available) = shelter.get() else {
            return view();
        };
        let count = status.sheltering();
        let label = if status.approaching > 0 {
            format!("{} inside · {} coming", status.occupied, status.approaching)
        } else {
            format!("Garrison {}/{}", status.occupied, status.capacity)
        };
        let row = view()
            .items_center()
            .gap_1()
            .child(text(label).text_xs().text_color(rgb(TEXT_MUTED)));
        let action = if count > 0 {
            "Return to work  I".into()
        } else if available > 0 {
            format!("Town Bell  ·  {available}  I")
        } else {
            return row;
        };
        row.child(hud_button(text(action), count > 0, move || {
            ctrl.dispatch(Action::Tactical(TacticalAction::TownBell))
        }))
    })
}

fn order_hint(h: &HudState) -> String {
    if h.march.stops != 0 {
        return format!(
            "{} more stops · Shift+right-click to extend the route · Z to stop",
            h.march.stops
        );
    }
    if let Some(info) = production::hint(h) {
        return info;
    }
    if let Some(task) = &h.selection.task_hint {
        return task.clone();
    }
    if let Some(entry) = h.selection.wonder.and_then(|w| h.catalog.wonders.entry(w)) {
        return cards::wonder_benefits(entry);
    }
    if let Some(effect) = h.selection.district {
        return district::hint(h, effect);
    }
    if let Some(attack) = h.selected_building.and_then(BuildingKind::attack_spec) {
        let hint = if h
            .tower_research
            .is_some_and(|research| research.damage == 0)
        {
            " Allegiance unlocks border attrition."
        } else {
            ""
        };
        return format!(
            "Fires on enemy troops within {} tiles.{hint}",
            attack.range / rise_core::FIXED_SCALE
        );
    }
    if let [(kind, _)] = h.selection.members.as_slice() {
        return maneuvers::unit_hint(*kind, h.age, h.selection.rank);
    }
    if h.hovered_rare.is_none() && h.selected_building == Some(BuildingKind::Market) {
        return rare_status(h);
    }
    selection_hint(h)
}

fn selection_hint(h: &HudState) -> String {
    match h.selected_building {
        Some(
            BuildingKind::City
            | BuildingKind::Barracks
            | BuildingKind::Stable
            | BuildingKind::SiegeFactory,
        ) => "Right-click ground to set a rally flag.",
        Some(BuildingKind::Airfield) => "Choose a flight, then a destination on the ground or minimap.",
        Some(BuildingKind::Harbor)=>"Fishing boats find shoals. Build a second Harbor for sea trade. Right-click water to set a rally flag.",
        Some(BuildingKind::Library) => "Civic unlocks another city and extends your borders.",
        Some(BuildingKind::Farm | BuildingKind::Woodcutter) => {
            "Assign a Citizen to start production."
        }
        Some(BuildingKind::Mine | BuildingKind::OilWell) => {
            "This site extracts resources automatically, up to your Commerce Cap."
        }
        Some(BuildingKind::Granary | BuildingKind::LumberMill | BuildingKind::Smelter) => {
            "Boosts production in the linked city."
        }
        Some(BuildingKind::Fort | BuildingKind::Watchtower) => "Protects nearby territory.",
        Some(BuildingKind::Market) => "Trade resources or train a Merchant to claim a rare good.",
        Some(BuildingKind::Wonder) => "Defend this monument to retain its bonuses.",
        None if h.selected_count == 0 => {
            "Drag to select units. WASD pans the map. Use the wheel to zoom."
        }
        None => "Right-click to move the group. Choose a portrait to select one unit type.",
    }
    .into()
}
