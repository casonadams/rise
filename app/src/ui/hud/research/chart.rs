use super::*;

pub(super) fn matrix(ctrl: Controller, selected: Signal<Milestone>) -> impl IntoElement {
    let mut board = view().gap_1();
    for track in TechTrack::ALL {
        board = board.child(lane(ctrl, selected, track));
    }
    view().gap_2().child(eras(ctrl, selected)).child(board)
}

fn eras(ctrl: Controller, selected: Signal<Milestone>) -> impl IntoElement {
    dynamic(move || {
        let n = if window().width.0 >= 865. && Layout::current() != Layout::Landscape {
            Age::ALL.len()
        } else {
            4
        };
        let mut strip = view().gap_1();
        for section in Age::ALL.chunks(n) {
            let mut row = view().flex_row().gap_1();
            for &age in section {
                row = row.child(cell(ctrl, selected, Milestone::Era(age)));
            }
            strip = strip.child(row);
        }
        strip
    })
}

fn lane(ctrl: Controller, selected: Signal<Milestone>, track: TechTrack) -> impl IntoElement {
    let label = || {
        window().width.0
            >= if Layout::current() == Layout::Landscape {
                810.
            } else {
                470.
            }
    };
    let mut row = view().flex_row().gap_1().items_center().child(
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .w(move || px(if label() { 102. } else { 28. }))
            .child(sprite(Sprite::research(track), 26.))
            .child(when(label, move || {
                text(track.label()).text_sm().text_color(rgb(TEXT_MAIN))
            })),
    );
    for rank in 1..=rise_core::MAX_TECH_LEVEL {
        row = row.child(cell(ctrl, selected, Milestone::Technology(track, rank)));
    }
    row
}

impl Stage {
    const fn colors(self) -> (u32, u32) {
        match self {
            Self::Complete => (0x123731, JADE),
            Self::Active | Self::Queued => (0x493825, TEXT_GOLD),
            Self::Ready => (0x214851, TEXT_MAIN),
            Self::Following => (BG_PAGE, TEXT_MUTED),
        }
    }

    fn mark(self) -> Option<Sprite> {
        match self {
            Self::Complete => Some(Sprite::COMPLETE),
            Self::Active => Some(Sprite::TIME),
            Self::Queued => Some(Sprite::QUEUED),
            Self::Ready | Self::Following => None,
        }
    }
}

fn cell(ctrl: Controller, selected: Signal<Milestone>, goal: Milestone) -> impl IntoElement {
    let stage = computed(move || ctrl.hud.with(|h| goal.stage(h)));
    dynamic(move || {
        let (base, ink) = stage.get().colors();
        let active = selected.get() == goal;
        let mut surface = view()
            .flex_1()
            .min_w(px(0.))
            .items_center()
            .justify_center()
            .bg(rgb(if active { 0x52452c } else { base }))
            .rounded_sm()
            .border_1()
            .border_color(rgb(if active { TEXT_GOLD } else { EDGE }))
            .cursor_pointer()
            .hover(|s| s.border_color(rgb(TEXT_GOLD)))
            .on_press(move || {
                ctrl.notice.set(None);
                selected.set(goal);
            });
        let ink = if active { TEXT_GOLD } else { ink };
        surface = match goal {
            Milestone::Era(age) => era_cell(surface, ink, age),
            Milestone::Technology(track, level) => rank_cell(surface, ink, ctrl, track, level),
        };
        if let Some(icon) = stage.get().mark() {
            let size = if window().width.0 < 560. { 10. } else { 14. };
            surface = surface.child(
                view()
                    .absolute()
                    .top(px(1.))
                    .right(px(1.))
                    .child(sprite(icon, size)),
            );
        }
        surface
    })
}

fn era_cell(surface: View, ink: u32, age: Age) -> View {
    let (height, icon, font) = match Layout::current() {
        Layout::Landscape => (44., 24., 10.),
        Layout::Full | Layout::Portrait | Layout::Short if window().width.0 < 470. => {
            (64., 36., 10.)
        }
        Layout::Full | Layout::Portrait | Layout::Short => (78., 46., 12.),
    };
    let small = font < 12.;
    let label = if small && age == Age::Enlightenment {
        "Enlight."
    } else {
        age.label().trim_end_matches(" Age")
    };
    surface
        .h(px(height))
        .child(sprite(Sprite::age(age), icon))
        .child(
            text(label)
                .text_center()
                .text_color(rgb(ink))
                .text_size(px(font)),
        )
}

fn rank_cell(surface: View, ink: u32, ctrl: Controller, track: TechTrack, level: u8) -> View {
    let split = Layout::current() == Layout::Landscape;
    let row = surface
        .flex_row()
        .gap_1()
        .h(px(if split { 32. } else { 38. }))
        .child(
            text(level.to_string())
                .text_sm()
                .text_color(rgb(ink))
                .font_weight(FontWeight::BOLD),
        );
    if split || window().width.0 < 850. {
        return row;
    }
    row.child(text("·").text_color(rgb(ink))).child(
        text(move || ctrl.hud.with(|h| milestone_value(h, track, level)))
            .text_size(px(11.))
            .text_color(rgb(ink)),
    )
}

fn milestone_value(h: &HudState, track: TechTrack, level: u8) -> String {
    let Some(tech) = h.tech.projected(track, level) else {
        return String::new();
    };
    match track {
        TechTrack::Military => format!("+{}%", tech.attack_percent() - 100),
        TechTrack::Civic => format!("{} cities", tech.city_limit(&h.council)),
        TechTrack::Commerce => format!("{} cap", tech.commerce_limit(&h.council)),
        TechTrack::Science => format!("−{}%", tech.discount_percent()),
    }
}
