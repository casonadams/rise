use super::{
    Controller, Progress, ReplayAction, TEXT_GOLD, TEXT_MAIN, accent, dispatch, timestamp,
};
use nsh_core::prelude::*;
use rise_core::Tick;

#[derive(Clone, Copy)]
struct Scale {
    start: Tick,
    duration: u64,
}

impl Scale {
    fn at(self, fraction: f32) -> Tick {
        let elapsed = (fraction.clamp(0., 1.) * self.duration as f32).round() as u64;
        Tick(self.start.0 + elapsed.min(self.duration))
    }

    fn fraction(self, time: Tick) -> f32 {
        time.0.saturating_sub(self.start.0) as f32 / self.duration.max(1) as f32
    }
}

pub(super) fn bar(ctrl: Controller) -> View {
    let row = view().px_3().py_1().gap_1();
    let Some(initial) = ctrl.progress.get_untracked() else {
        return row;
    };
    row.child(
        view()
            .flex_row()
            .justify_between()
            .items_center()
            .gap_3()
            .child(
                text(move || {
                    ctrl.progress
                        .with(|p| p.as_ref().map(time).unwrap_or_default())
                })
                .text_sm()
                .text_color(rgb(TEXT_GOLD)),
            )
            .child(rail(ctrl, &initial))
            .child(
                text(timestamp(initial.end))
                    .text_sm()
                    .text_color(rgb(TEXT_GOLD)),
            ),
    )
    .child(when(
        move || {
            ctrl.progress
                .with(|p| p.as_ref().and_then(|p| p.fault).is_some())
        },
        move || {
            text(move || {
                ctrl.progress
                    .with(|p| p.as_ref().and_then(|p| p.fault).unwrap_or_default())
            })
            .text_color(rgb(0xf59679))
            .text_sm()
        },
    ))
}

fn rail(ctrl: Controller, initial: &Progress) -> View {
    let scale = Scale {
        start: initial.start,
        duration: initial.end.0.saturating_sub(initial.start.0),
    };
    let width = signal(1.);
    let played = computed(move || {
        ctrl.progress
            .with(|p| p.as_ref().map_or(0., |p| scale.fraction(p.position)))
    });
    let mut rail = view()
        .h(px(30.))
        .w_full()
        .justify_center()
        .cursor_pointer()
        .overflow_hidden()
        .on_layout(move |area: &Bounds<Points>| width.set(area.size.width.0.max(1.)))
        .on_press(move |event: &PressEvent| {
            let tick = scale.at(event.position.x.0 / width.get());
            dispatch(ctrl, ReplayAction::Jump(tick));
        })
        .child(
            view().w_full().h(px(6.)).bg(rgb(0x285157)).child(
                view()
                    .w(move || px(played.get() * width.get()))
                    .h_full()
                    .bg(rgb(TEXT_GOLD)),
            ),
        );
    for mark in initial.moments.iter() {
        let ratio = scale.fraction(mark.tick);
        rail = rail.child(
            view()
                .absolute()
                .top(px(8.))
                .h(px(14.))
                .w(px(3.))
                .left(move || px(width.get() * ratio))
                .bg(rgb(accent(mark.owner)))
                .pointer_events(PointerEvents::None),
        );
    }
    rail.flex_1().child(
        view()
            .absolute()
            .top(px(5.))
            .w(px(5.))
            .h(px(20.))
            .rounded_sm()
            .left(move || px((width.get() - 5.) * played.get()))
            .bg(rgb(TEXT_MAIN))
            .pointer_events(PointerEvents::None),
    )
}

fn time(p: &Progress) -> String {
    if let Some(target) = p.seeking {
        return format!("{} → {}", timestamp(p.position), timestamp(target));
    }
    timestamp(p.position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replay_that_starts_on_resync_maps_the_scrubber_to_its_recorded_interval() {
        let scale = Scale {
            start: Tick(170),
            duration: 1200,
        };
        for (ratio, expected) in [(-1., 170), (0., 170), (0.5, 770), (1., 1370), (2., 1370)] {
            assert_eq!(scale.at(ratio), Tick(expected));
            assert_eq!(scale.fraction(Tick(expected)), ratio.clamp(0., 1.));
        }
    }
}
