use super::{Deck, council, diplomacy, dock, economy, quick_select, strategy};
use crate::game::Controller;
use crate::match_state::{HudState, QuickSelect};
use crate::ui::style::{BG_PANEL, EDGE, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, sprite};
use nsh_core::prelude::*;
use rise_core::{BuildingKind, ResourceKind, UnitKind};
use rise_render::art::{Architecture, CommandIcon, Sprite};
use rise_render::sites::SiteLabels;

#[derive(Clone, Copy)]
struct Finder {
    target: QuickSelect,
    label: &'static str,
    key: &'static str,
    icon: fn(Architecture) -> Sprite,
    help: &'static str,
}

impl Finder {
    const ALL: [Self; 9] = [
        Self {
            target: QuickSelect::Building(BuildingKind::City),
            label: "City",
            key: "c",
            icon: |design| Sprite::capital(design.nation, design.age),
            help: "Cycle through cities to train citizens, plan districts or set a rally point.",
        },
        Self {
            target: QuickSelect::Unit(UnitKind::Citizen),
            label: "Citizen",
            key: "v",
            icon: |_| Sprite::POPULATION,
            help: "Cycle through citizens to build, gather or repair.",
        },
        Self {
            target: QuickSelect::Army,
            label: "Army",
            key: "m",
            icon: |_| Sprite::BANNERS,
            help: "Select all land forces.",
        },
        Self {
            target: QuickSelect::Building(BuildingKind::Library),
            label: "Library",
            key: "l",
            icon: |_| Sprite::LIBRARY,
            help: "Find a library. Press Shift+L to open the research tree.",
        },
        Self {
            target: QuickSelect::Unit(UnitKind::Scout),
            label: "Scout",
            key: "'",
            icon: |_| Sprite::COMPASS,
            help: "Find your next scout and send them to explore.",
        },
        Self {
            target: QuickSelect::Military,
            label: "Next unit",
            key: ",",
            icon: |_| Sprite::command(CommandIcon::Hold),
            help: "Cycle through combat units, including ships.",
        },
        Self {
            target: QuickSelect::IdleCitizen,
            label: "Idle",
            key: ".",
            icon: |_| Sprite::HOURGLASS,
            help: "Find an idle citizen. Turn on Labels to send them straight to work.",
        },
        Self {
            target: QuickSelect::Building(BuildingKind::Harbor),
            label: "Harbor",
            key: "j",
            icon: |_| Sprite::command(CommandIcon::Voyage),
            help: "Cycle through harbors to train ships.",
        },
        Self {
            target: QuickSelect::Fleet,
            label: "Fleet",
            key: "n",
            icon: |_| Sprite::command(CommandIcon::Attack),
            help: "Select all naval combat units.",
        },
    ];

    fn visible(self, hud: &HudState) -> bool {
        match self.target {
            QuickSelect::Fleet => hud.catalog.has_unit(UnitKind::Warship),
            QuickSelect::Building(BuildingKind::Harbor) => hud.catalog.has(BuildingKind::Harbor),
            QuickSelect::Unit(_)
            | QuickSelect::Building(_)
            | QuickSelect::Entity(_)
            | QuickSelect::Army
            | QuickSelect::IdleCitizen
            | QuickSelect::Military => true,
        }
    }

    fn button(self, ctrl: Controller, deck: Signal<Option<Deck>>, icon: Sprite) -> View {
        let idle = move || ctrl.hud.with(|h| h.idle_citizens);
        let label = text(move || {
            if self.target == QuickSelect::IdleCitizen {
                format!("{} {}", self.label, idle())
            } else {
                self.label.to_string()
            }
        });
        tool(
            icon,
            label,
            self.key,
            self.help,
            move || {
                if self.target == QuickSelect::IdleCitizen && idle() > 0 {
                    SignalColor::Gold
                } else {
                    SignalColor::Normal
                }
            },
            move || quick_select(ctrl, deck, self.target),
        )
    }
}

pub(super) fn target(key: &str) -> Option<QuickSelect> {
    Finder::ALL
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.target)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SignalColor {
    Normal,
    Gold,
    Active,
}

pub(super) fn tool(
    icon: Sprite,
    name: Text,
    key: &'static str,
    help: &'static str,
    color: impl Fn() -> SignalColor + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> View {
    let lit = move || color() != SignalColor::Normal;
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .h(px(31.))
        .px(px(3.))
        .bg(move || {
            rgb(match color() {
                SignalColor::Active => 0x25524e,
                SignalColor::Gold => 0x433924,
                SignalColor::Normal => BG_PANEL,
            })
        })
        .border_b_1()
        .border_color(move || rgb(if lit() { TEXT_GOLD } else { EDGE }))
        .rounded_xs()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(0x245057)).border_color(rgb(TEXT_GOLD)))
        .active(|s| s.opacity(0.75))
        .on_press(on_press)
        .child(when(
            || window().width.0 >= 1350. || super::compact(),
            move || sprite(icon, 23.),
        ))
        .child(
            name.text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || rgb(if lit() { TEXT_GOLD } else { TEXT_MAIN })),
        )
        .child(when(|| window().width.0 >= 1100., move || keycap(key)))
        .tooltip(
            view()
                .max_w(px(265.))
                .p_2()
                .gap_1()
                .bg(rgb(BG_PANEL))
                .border_1()
                .border_color(rgb(EDGE))
                .child(text(help).text_sm().text_color(rgb(TEXT_MAIN))),
        )
}

fn keycap(key: &str) -> View {
    view()
        .min_w(px(16.))
        .px(px(3.))
        .h(px(17.))
        .rounded_xs()
        .bg(rgb(0x071b20))
        .border_1()
        .border_color(rgb(0x355257))
        .justify_center()
        .items_center()
        .child(
            text(if key.len() == 1 {
                key.to_ascii_uppercase()
            } else {
                key.to_owned()
            })
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(TEXT_MUTED)),
        )
}

pub(super) fn strip(ctrl: Controller, deck: Signal<Option<Deck>>) -> View {
    let mut row = view()
        .flex_row()
        .flex_wrap()
        .max_w(|| px((window().width.0 - 24.).max(0.)))
        .items_center()
        .gap_1()
        .child(tool(
            Sprite::command(CommandIcon::Map),
            text("Map"),
            "g",
            "View borders, resources, trade routes and allied requests.",
            || SignalColor::Normal,
            move || strategy::shortcut(ctrl, "g"),
        ));
    for finder in Finder::ALL {
        let icon = computed(move || ctrl.hud.with(|h| (finder.icon)(h.architecture())));
        row = row.child(when(
            move || ctrl.hud.with(|hud| finder.visible(hud)),
            move || dynamic(move || finder.button(ctrl, deck, icon.get())),
        ));
    }
    row.child(council::shortcut(ctrl))
        .child(tool(
            Sprite::resource(ResourceKind::Wealth),
            text("Economy"),
            "b",
            "Manage income, commerce limits and workers.",
            || SignalColor::Normal,
            move || economy::open(ctrl, ResourceKind::Food),
        ))
        .child(diplomacy::shortcut(ctrl))
        .child(tool(
            Sprite::command(CommandIcon::Journal),
            text("Labels"),
            "Tab",
            "Show names and jobs. Select a gold plus to assign an idle citizen.",
            move || {
                if ctrl.hud.with(|h| h.labels == SiteLabels::Hidden) {
                    SignalColor::Normal
                } else {
                    SignalColor::Active
                }
            },
            move || strategy::labels(ctrl),
        ))
        .child(dock::garrison(ctrl))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_shortcuts_on_the_toolbar_are_unique_and_case_sensitive() {
        for finder in Finder::ALL {
            assert_eq!(target(finder.key), Some(finder.target));
        }
        assert_eq!(target("L"), None);
    }
}
