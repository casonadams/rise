use super::{CombatControls, CommandMode, HudState, TacticalAction};
use crate::game::{Action, Controller};
use crate::match_state::{Assignment, FieldOrder, MarchInput};
use crate::ui::style::{BG_PANEL, BG_SECONDARY, EDGE, TEXT_GOLD, TEXT_MAIN, sprite};
use nsh_core::prelude::*;
use rise_core::sim::Formation;
use rise_render::art::{CommandIcon, Sprite};

pub(super) fn prompt(goal: Assignment) -> String {
    match goal {
        Assignment::Patrol => "Choose a point to patrol back and forth. Esc cancels.".into(),
        Assignment::Escort => "Choose a friendly unit to follow. Esc cancels.".into(),
        Assignment::Repair => format!(
            "Choose a damaged building  ·  1 timber restores up to {} HP",
            rise_core::sim::REPAIR_PER_TIMBER
        ),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Tool {
    Attack,
    Formation(Formation),
    Waypoint,
    Direct(FieldOrder),
    Stop,
}

enum ToolIcon {
    Atlas(CommandIcon),
    Ranks(Formation),
    Care,
}

impl ToolIcon {
    fn render(self) -> impl IntoElement {
        use nsh_core::element::ImageSrc;
        match self {
            Self::Atlas(icon) => sprite(Sprite::command(icon), 31.).into_element(),
            Self::Care => {
                sprite(Sprite::service(rise_core::sim::AirService::Relief), 31.).into_element()
            }
            Self::Ranks(shape) => {
                let markup = rise_render::art::formation_svg(shape);
                svg(ImageSrc::svg_markup(&markup))
                    .w(px(31.))
                    .h(px(31.))
                    .into_element()
            }
        }
    }
}

impl Tool {
    fn display(self) -> (&'static str, &'static str, ToolIcon) {
        use ToolIcon::{Atlas, Ranks};
        match self {
            Self::Attack => ("Attack", "Shift+A", Atlas(CommandIcon::Attack)),
            Self::Formation(shape) => (shape.label(), "U", Ranks(shape)),
            Self::Waypoint => ("Waypoints", "K", Atlas(CommandIcon::Map)),
            Self::Direct(FieldOrder::Recover) => ("Recover", "Shift+R", ToolIcon::Care),
            Self::Direct(FieldOrder::Hold) => ("Hold", "H", Atlas(CommandIcon::Hold)),
            Self::Direct(FieldOrder::Explore) => ("Explore", "Q", Atlas(CommandIcon::Explore)),
            Self::Direct(FieldOrder::Target(Assignment::Patrol)) => {
                ("Patrol", "P", Atlas(CommandIcon::Patrol))
            }
            Self::Direct(FieldOrder::Target(Assignment::Escort)) => {
                ("Escort", "E", Atlas(CommandIcon::Escort))
            }
            Self::Direct(FieldOrder::Target(Assignment::Repair)) => {
                ("Repair", "R", Atlas(CommandIcon::Repair))
            }
            Self::Stop => ("Stop", "Z", Atlas(CommandIcon::Stop)),
        }
    }

    fn help(self) -> String {
        match self {
            Self::Attack => {
                "Target an enemy, or advance while engaging enemies along the way.".into()
            }
            Self::Formation(shape) => {
                let bonus = match shape {
                    Formation::Block => "Each unit travels at its own speed.",
                    Formation::Line => "A wide front with ranged troops behind.",
                    Formation::Column => "A narrow march for crossings.",
                    Formation::Wedge => "The point leads and the flanks spread behind it.",
                };
                format!(
                    "{}  ·  {bonus} Press U to change shape. Right-drag to face.",
                    shape.label()
                )
            }
            Self::Waypoint => "Add a stop to this route, or Shift+right-click the map.".into(),
            Self::Direct(FieldOrder::Recover) => format!(
                "Send wounded units to a city or fort, ships to a harbor. +{} HP/s after {}s without a hit.",
                rise_core::sim::RECOVERY_PER_SECOND,
                rise_core::sim::RECOVERY_DELAY,
            ),
            Self::Direct(FieldOrder::Hold) => "Stay here and engage enemies in reach.".into(),
            Self::Direct(FieldOrder::Explore) => {
                "Scout ahead. Stop at ruins to find supplies and mark them for settlement.".into()
            }
            Self::Direct(FieldOrder::Target(goal)) => prompt(goal),
            Self::Stop => "Cancel current orders. Idle troops may pursue nearby enemies.".into(),
        }
    }

    fn edge(self, mode: CommandMode, scouting: bool) -> u32 {
        if self.active(mode) || (self == Self::Direct(FieldOrder::Explore) && scouting) {
            TEXT_GOLD
        } else {
            EDGE
        }
    }

    fn active(self, mode: CommandMode) -> bool {
        match self {
            Self::Attack => mode == CommandMode::Attack,
            Self::Waypoint => mode == CommandMode::Waypoint,
            Self::Formation(_) => false,
            Self::Direct(FieldOrder::Target(goal)) => mode == CommandMode::Target(goal),
            Self::Direct(FieldOrder::Explore | FieldOrder::Hold | FieldOrder::Recover)
            | Self::Stop => false,
        }
    }

    fn press(self, ctrl: Controller) {
        let order = match self {
            Self::Attack => TacticalAction::March(MarchInput::Attack),
            Self::Formation(_) => TacticalAction::March(MarchInput::CycleFormation),
            Self::Waypoint => TacticalAction::March(MarchInput::AddWaypoint),
            Self::Direct(action) => TacticalAction::Direct(action),
            Self::Stop => TacticalAction::Stop,
        };
        ctrl.hint.set(None);
        ctrl.dispatch(Action::Tactical(order));
    }
}

fn tools(h: &HudState) -> Vec<Tool> {
    if h.selected_count == 0 && h.catalog.explorer.is_some() {
        return vec![Tool::Direct(FieldOrder::Explore)];
    }
    let mut tools = Vec::new();
    if h.selected_count > 0 && h.selected_building.is_none() {
        if h.combat != CombatControls::Unavailable {
            tools.push(Tool::Attack);
        }
        tools.extend(h.selection.orders.iter().copied().map(Tool::Direct));
        if h.selected_count > 1 {
            tools.push(Tool::Formation(h.march.formation));
        }
        tools.push(Tool::Waypoint);
        tools.push(Tool::Stop);
    }
    tools
}

pub(super) fn shortcut(ctrl: Controller, key: &str) {
    if let Some(tool) = ctrl
        .hud
        .with(tools)
        .into_iter()
        .find(|tool| tool.display().1.eq_ignore_ascii_case(key))
    {
        tool.press(ctrl);
    }
}

pub(super) fn buttons(ctrl: Controller) -> impl IntoElement {
    let selection = computed(move || ctrl.hud.with(|h| (tools(h), h.command_mode)));
    let scout = computed(move || super::coach::scouting(ctrl));
    dynamic(move || {
        let (tools, mode) = selection.get();
        let mut row = view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_1()
            .flex_1();
        for tool in tools {
            let (label, key, icon) = tool.display();
            let shortcut = if matches!(tool, Tool::Formation(_)) {
                format!("{key} · Shape")
            } else {
                key.to_owned()
            };
            row = row.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(48.))
                    .min_w(px(108.))
                    .max_w(px(140.))
                    .flex_1()
                    .rounded_sm()
                    .border_1()
                    .bg(rgb(if tool.active(mode) {
                        BG_SECONDARY
                    } else {
                        BG_PANEL
                    }))
                    .border_color(move || rgb(tool.edge(mode, scout.get())))
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(TEXT_GOLD)).bg(rgb(BG_SECONDARY)))
                    .active(|s| s.opacity(0.78))
                    .on_mouse_enter(move |_: &MouseEvent| ctrl.hint.set(Some(tool.help())))
                    .on_mouse_leave(move |_: &MouseEvent| ctrl.hint.set(None))
                    .on_press(move || tool.press(ctrl))
                    .child(icon.render())
                    .child(
                        view()
                            .child(
                                text(label)
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT_MAIN)),
                            )
                            .child(text(shortcut).text_size(px(11.)).text_color(rgb(TEXT_GOLD))),
                    ),
            );
        }
        row
    })
}

pub(super) fn composition(ctrl: Controller) -> impl IntoElement {
    let group = computed(move || ctrl.hud.with(|h| (h.age, h.selection.members.clone())));
    dynamic(move || {
        let (age, members) = group.get();
        let mut row = view().flex_row().items_center().flex_wrap().gap_1();
        for (kind, count) in members {
            let label = kind.era_label(age);
            row = row.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .h(px(39.))
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(EDGE))
                    .bg(rgb(BG_PANEL))
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(TEXT_GOLD)).bg(rgb(BG_SECONDARY)))
                    .active(|s| s.opacity(0.78))
                    .on_mouse_enter(move |_: &MouseEvent| {
                        ctrl.hint
                            .set(Some(format!("Select only {label} units in this group")))
                    })
                    .on_mouse_leave(move |_: &MouseEvent| ctrl.hint.set(None))
                    .on_press(move || {
                        ctrl.hint.set(None);
                        ctrl.dispatch(Action::Tactical(TacticalAction::SelectKind(kind)));
                    })
                    .child(sprite(Sprite::unit(kind, age), 33.))
                    .child(
                        text(count.to_string())
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT_GOLD)),
                    )
                    .child(text(label).text_xs().text_color(rgb(TEXT_MAIN))),
            );
        }
        row
    })
}

pub(super) fn unit_hint(
    kind: rise_core::UnitKind,
    age: rise_core::Age,
    service: Option<rise_core::sim::Service>,
) -> String {
    use rise_core::{FIXED_SCALE, UnitKind};
    let spec = kind.spec_in(age);
    let help=match kind {
        UnitKind::Scout=>return format!("Sight {} tiles  ·  Explore charts new ground automatically. Right-click to set a course.",spec.vision_radius),
        UnitKind::SupplyWagon=>return format!("Shields troops within {} tiles from attrition. Escort a unit to follow it.",rise_core::sim::SUPPLY_RANGE/FIXED_SCALE),
        UnitKind::FishingBoat=>return "Works a discovered shoal automatically. Send nearer a free shoal to redirect it.".into(),
        UnitKind::TradeShip=>return "Trades between harbors. A longer route earns more Wealth once the first round trip is complete.".into(),
        UnitKind::Warship=>"Patrol channels and intercept transports.".into(),
        UnitKind::Caravan=>return "Trades between your cities automatically. Keep the roads clear.".into(),
        UnitKind::Merchant=>return "Right-click a rare resource to trade for its national bonus.".into(),
        UnitKind::Citizen=>return "Right-click a workplace or deposit to gather. Repair damaged buildings with timber.".into(),
        UnitKind::Hoplite=>format!("Counters {}. Can capture breached cities.",UnitKind::Cavalry.era_label(age)),
        UnitKind::Slinger=>format!("Counters {}. Can capture breached cities.",UnitKind::Hoplite.era_label(age)),
        UnitKind::Cavalry=>format!("Counters {} and {}.",UnitKind::Slinger.era_label(age),UnitKind::Siege.era_label(age)),
        UnitKind::Siege=>format!("Deals {}% damage to buildings.",spec.building_damage_pct),
    };
    let range = (spec.range as f32) / (FIXED_SCALE as f32);
    let bonus = service.map_or_else(String::new, |record| {
        let rank = record.rank();
        match rank {
            rise_core::sim::Rank::Regular => format!("   ·   {} XP", record.experience()),
            rise_core::sim::Rank::Seasoned
            | rise_core::sim::Rank::Veteran
            | rise_core::sim::Rank::Elite => {
                format!("   ·   {} +{}%", rank.label(), rank.attack_bonus())
            }
        }
    });
    format!(
        "Base attack {}   ·   Range {range}{bonus}   ·   {help}",
        spec.attack
    )
}
