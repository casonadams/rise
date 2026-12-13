use super::{
    Action, BuildChoice, CommandMode, Control, Controller, Deck, Guidance, HudState, Lesson,
    QuickSelect,
};
use crate::ui::style::{TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, sprite};
use nsh_core::prelude::*;
use rise_core::{Age, BuildingKind, UnitKind};
use rise_render::art::{CommandIcon, Sprite};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    Select(QuickSelect),
    Do,
    Resume,
    Locate(BuildingKind),
    Hold,
}

#[derive(Clone, PartialEq, Eq)]
struct Prompt {
    icon: Sprite,
    title: &'static str,
    detail: String,
    label: &'static str,
    link: Link,
}

impl Lesson {
    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Study(goal) => (goal.title, goal.label),
            Self::Citizen => ("Train a builder", "Train Citizen"),
            Self::Scout => ("Explore the frontier", "Explore"),
            Self::Settler => ("Prepare a settler", ""),
            Self::Researching => ("Research underway", ""),
            Self::Recruiting => ("Preparing a builder", ""),
            Self::City => ("Found a second city", "Place City"),
            Self::Settling => ("Building a new city", ""),
            Self::Classical => ("Enter the Classical Age", "Advance to Classical"),
            Self::Advancing => ("Advancing to Classical", ""),
            Self::Granary => ("Boost the harvest", "Place Granary"),
            Self::Storing => ("Granary under construction", ""),
            Self::Staff => ("Bring in the harvest", "Manage food"),
            Self::Library => ("Restore research", "Place Library"),
        }
    }
    fn detail(self) -> &'static str {
        match self {
            Self::Study(goal) => goal.detail,
            Self::Citizen => {
                "Select your capital and train a Citizen. Your other workers can keep supplying food and timber."
            }
            Self::Scout => {
                "Choose Explore to reveal the map and survey lost landmarks. The first scout to finish earns a cache."
            }
            Self::Researching => {
                "Each Library studies one project at a time. Build more Libraries to research in parallel."
            }
            Self::Settler => {
                "An idle Citizen can found a city when Civic finishes. Look for clear ground near resources beyond the capital."
            }
            Self::Recruiting => {
                "The Citizen will appear beside your city. The idle worker button will take you there."
            }
            Self::City => {
                "Select an idle Citizen. Place the City on clear land at least six tiles from any other city."
            }
            Self::Settling => {
                "Leave the builder at work. The new city will extend your borders and raise population capacity."
            }
            Self::Classical => {
                "Choose Classical Age at the Library. Keep your farms staffed to build up food."
            }
            Self::Advancing => {
                "The next age unlocks Granaries. Use C to visit your cities or B to check your income."
            }
            Self::Granary => {
                "Choose a Citizen and place a Granary near the capital. Look for the preview showing three staffed farms."
            }
            Self::Storing => {
                "Keep your farms staffed while the builder works. Open Goals to check progress."
            }
            Self::Staff => {
                "Check Food in the economy panel. Staff three Farms near a Granary, adding Farms if needed."
            }
            Self::Library => "Build a Library to resume learning and unlock new ages.",
        }
    }
    fn icon(self, h: &HudState) -> Sprite {
        let building = |kind| h.architecture().building(kind);
        match self {
            Self::Study(goal) => Sprite::research(goal.track),
            Self::Scout => Sprite::command(CommandIcon::Explore),
            Self::Citizen | Self::Recruiting | Self::Settler => {
                Sprite::unit(UnitKind::Citizen, h.age)
            }
            Self::Library | Self::Researching => building(BuildingKind::Library),
            Self::City | Self::Settling => building(BuildingKind::City),
            Self::Granary | Self::Storing => building(BuildingKind::Granary),
            Self::Classical | Self::Advancing => {
                Sprite::capital(h.selection.nation, Age::Classical)
            }
            Self::Staff => building(BuildingKind::Farm),
        }
    }

    fn prompt(self, h: &HudState, paused: bool) -> Prompt {
        let (title, label) = self.labels();
        let detail = self.detail();
        let mut tip = Prompt {
            title,
            detail: detail.into(),
            label,
            icon: self.icon(h),
            link: Link::Do,
        };
        if let Some(target) = self.select(h) {
            return tip.selecting(target);
        }
        if let Some(command) = self.command() {
            let problem = if let Action::StartBuild(choice) = command {
                if h.command_mode == CommandMode::Place(choice) {
                    return tip.placing(choice);
                }
                crate::match_state::shortfall(h.resources, h.catalog.price(choice))
            } else {
                crate::game::action_problem(h, &command)
            };
            if let Some(error) = problem {
                tip.detail = format!("{error} {detail}");
            } else {
                return tip;
            }
        }
        tip.link = if paused { Link::Resume } else { Link::Hold };
        tip.label = if paused { "Resume" } else { "" };
        tip
    }
}

impl Prompt {
    fn body(self, wide: bool) -> View {
        let mut panel = view().gap_1().flex_1();
        if wide {
            panel = panel
                .child(
                    text(self.title)
                        .text_sm()
                        .text_color(rgb(TEXT_GOLD))
                        .font_weight(FontWeight::BOLD),
                )
                .child(text(self.detail).text_sm().text_color(rgb(TEXT_MAIN)));
        }
        if self.link != Link::Hold {
            panel = panel.child(
                text(format!("{}  ›", self.label))
                    .text_sm()
                    .text_color(rgb(0x9ce5cb))
                    .font_weight(FontWeight::BOLD),
            );
        } else if !wide {
            panel = panel.child(text(self.title).text_sm().text_color(rgb(TEXT_GOLD)));
        }
        panel
    }

    fn selecting(mut self, target: QuickSelect) -> Self {
        self.link = Link::Select(target);
        self.label = match target {
            QuickSelect::Building(BuildingKind::Library) => "Select Library",
            QuickSelect::Building(_) => "Select City",
            QuickSelect::Unit(UnitKind::Scout) | QuickSelect::Entity(_) => "Select Scout",
            QuickSelect::Unit(_) | QuickSelect::IdleCitizen => "Select builder",
            QuickSelect::Army | QuickSelect::Fleet | QuickSelect::Military => "Select",
        };
        self
    }

    fn placing(mut self, choice: BuildChoice) -> Self {
        self.link = Link::Locate(choice.building_kind());
        self.label = "Show a site";
        self.detail = if choice == BuildChoice::Building(BuildingKind::Granary) {
            "Choose an open tile near the capital. Mint diamonds mark cities with staffed farms."
        } else {
            "Choose a clear tile on the map. Mint diamonds mark suggested sites. Esc cancels."
        }
        .into();
        self
    }
}

fn go(ctrl: Controller, deck: Signal<Option<Deck>>, goal: Lesson, link: Link) {
    let action = match link {
        Link::Hold => return,
        Link::Locate(kind) => Some(Action::Camera(crate::game::CameraAction::FocusSite(kind))),
        Link::Do => goal.command(),
        Link::Select(target) => Some(Action::QuickSelect(target)),
        Link::Resume => Some(Action::Session(Control::Pause)),
    };
    if let Some(action) = action {
        deck.set(None);
        if let Action::StartBuild(BuildChoice::Building(BuildingKind::Granary)) = action {
            ctrl.dispatch(Action::Camera(crate::game::CameraAction::FocusSite(
                BuildingKind::Granary,
            )));
        }
        ctrl.dispatch(action);
    }
}

pub(super) fn prompt(
    ctrl: Controller,
    deck: Signal<Option<Deck>>,
    goal: Lesson,
) -> impl IntoElement {
    let advice = computed(move || ctrl.hud.with(|h| goal.prompt(h, ctrl.paused.get())));
    let alarm = computed(move || ctrl.hud.with(|h| h.standings.alert.is_some()));
    dynamic(move || {
        let tip = advice.get();
        let wide = window().width.0 >= 780. && window().height.0 >= 590.;
        if alarm.get() && !wide {
            return view().absolute().into_element();
        }
        let link = tip.link;
        let mut body = view()
            .flex_row()
            .flex_1()
            .items_center()
            .gap_2()
            .p_2()
            .child(sprite(tip.icon, if wide { 42. } else { 25. }))
            .child(tip.body(wide));
        if link != Link::Hold {
            body = body
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x174449)))
                .on_press(move || go(ctrl, deck, goal, link));
        }
        callout(ctrl, body, move || ctrl.set_guidance(Guidance::Off)).into_element()
    })
}

pub(in crate::ui::hud) fn callout(
    ctrl: Controller,
    body: View,
    close: impl Fn() + 'static,
) -> View {
    let wide = window().width.0 >= 780. && window().height.0 >= 590.;
    view()
        .absolute()
        .top(move || {
            px(if ctrl.hud.with(|h| h.standings.alert.is_some()) {
                54.
            } else {
                10.
            })
        })
        .right(px(12.))
        .w(px(if wide {
            318.
        } else {
            (window().width.0 - 24.).min(247.)
        }))
        .flex_row()
        .items_start()
        .rounded_sm()
        .border_1()
        .border_color(rgb(0x97805a))
        .bg(rgba(0x082128f2))
        .child(body)
        .child(
            view()
                .cursor_pointer()
                .p_2()
                .hover(|s| s.bg(rgb(0x25464c)))
                .on_press(close)
                .child(text("×").text_size(px(18.)).text_color(rgb(TEXT_MUTED))),
        )
}
