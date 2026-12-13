mod chart;
mod orders;
mod report;

use crate::{
    game::{Action, Controller, CrownAction},
    match_state::Voyage,
    skirmish::SoloSetup,
    ui::style::{
        BG_PAGE, BG_PANEL, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED,
        button, caption, sprite,
    },
};
use nsh_core::prelude::*;
use rise_core::{
    Nation,
    crown::{Funding, House, Province, REQUIRED_PROVINCES, Reign, SEASONS},
};
use rise_render::art::Sprite;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Orders,
    Council,
    Report,
    Guide,
    Replace,
}

#[derive(Clone, Copy)]
struct Board {
    ctrl: Controller,
    selected: Signal<Province>,
    funding: Signal<Funding>,
    tab: Signal<Tab>,
}

impl Board {
    fn pick(self, place: Province) {
        self.selected.set(place);
        self.funding.set(Funding::Standard);
        self.ctrl.notice.set(None);
        self.tab.set(Tab::Orders);
    }

    fn dispatch(self, order: CrownAction) {
        if matches!(order, CrownAction::Order(_)) {
            self.tab.set(Tab::Report);
        }
        self.ctrl.dispatch(Action::Crown(order))
    }
}

pub(super) fn entry(ctrl: Controller) -> View {
    let ongoing = Voyage::exists();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .p_2()
        .rounded_sm()
        .bg(rgba(0x152e33ed))
        .border_1()
        .border_color(rgb(0x90784e))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BG_SECONDARY)).border_color(rgb(TEXT_GOLD)))
        .on_press(move || ctrl.dispatch(Action::Crown(CrownAction::Open)))
        .child(sprite(Sprite::COMPASS, 42.))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text("Crown of Tides")
                        .font_family(SERIF)
                        .text_size(px(21.))
                        .text_color(rgb(TEXT_GOLD)),
                )
                .child(
                    text(if ongoing {
                        "Continue grand campaign"
                    } else {
                        "Grand campaign  ·  Three realms"
                    })
                    .text_size(px(13.))
                    .text_color(rgb(TEXT_MUTED)),
                ),
        )
        .child(
            text("›")
                .font_family(SERIF)
                .text_3xl()
                .text_color(rgb(TEXT_GOLD)),
        )
}

pub(super) fn screen(ctrl: Controller) -> View {
    let arriving = ctrl
        .reign
        .with_untracked(|state| state.as_ref().is_some_and(|s| !s.events().is_empty()));
    let nation = ctrl.reign.with_untracked(|state| {
        state
            .as_ref()
            .map_or(Nation::Rome, |s| s.nation(House::Player))
    });
    let gallery = super::nations::Gallery::new(signal(SoloSetup::new(nation)));
    let board = Board {
        ctrl,
        selected: signal(Province::Haven),
        funding: signal(Funding::Standard),
        tab: signal(if arriving { Tab::Report } else { Tab::Orders }),
    };
    view()
        .flex_1()
        .child(native("rise.crown").absolute().inset_0())
        .child(
            scroll().flex_1().bg(rgba(0x03171ee7)).child(
                view()
                    .min_h(|| px(window().height.0))
                    .py_2()
                    .items_center()
                    .justify_center()
                    .child(dynamic(move || {
                        let state = ctrl.reign.get();
                        if let Some(s) = state.as_ref()
                            && board.tab.get() != Tab::Replace
                        {
                            return campaign(board, s);
                        }
                        introduction(board, gallery)
                    })),
            ),
        )
        .child(gallery.layer())
}

fn introduction(board: Board, gallery: super::nations::Gallery) -> View {
    let draft = gallery.setup;
    let resume = board.ctrl.reign.with_untracked(Option::is_some);
    let replacing = Voyage::exists();
    view().w(||px((window().width.0-20.).min(468.)))
        .gap_3().p_4().rounded_md().bg(rgba(0x0b2428f8))
        .border_1().border_color(rgb(0xa28456))
        .child(view().items_center().child(sprite(Sprite::COMPASS,74.)).child(title()))
        .child(text(goal()).text_center().text_color(rgb(TEXT_MAIN)))
        .child(caption("YOUR NATION"))
        .child(gallery.picker())
        .child(view().flex_row().items_center().justify_between()
            .px_3().py_2().cursor_pointer()
            .bg(rgb(BG_SECONDARY)).rounded_sm().border_1().border_color(rgb(EDGE))
            .on_press(move||draft.update(|s|s.difficulty=s.difficulty.next()))
            .child(caption("DIFFICULTY"))
            .child(text(move||format!("{}   ›",draft.get().difficulty.label())).text_color(rgb(TEXT_MAIN))))
        .child(text(if replacing{"A new campaign will replace your current Crown of Tides save."}else{
            "Spend coins to settle provinces or lead your nation in real-time battles. Your campaign saves separately on this device."
        }).text_sm().text_center().text_color(rgb(if replacing{TEXT_GOLD}else{TEXT_MUTED})))
        .child(view().flex_row().gap_2()
            .child(button("Back",Emphasis::Secondary,move||{
                if resume {board.tab.set(Tab::Guide);} else{board.ctrl.dispatch(Action::Leave);}
            }))
            .child(button(if replacing{"Replace save"}else{"Begin campaign"},Emphasis::Primary,move||{
                let s=draft.get();
                board.pick(Province::Haven);
                board.dispatch(CrownAction::Begin(s.nation,s.difficulty))
            })))
        .child(notice(board.ctrl))
}

fn notice(ctrl: Controller) -> impl IntoElement {
    when(
        move || ctrl.notice.get().is_some(),
        move || {
            text(move || ctrl.notice.get().unwrap_or_default())
                .text_sm()
                .text_color(rgb(TEXT_GOLD))
        },
    )
}

fn goal() -> String {
    format!(
        "Hold Meridian and {} other provinces for two seasons in a row, or lead in renown after season {SEASONS}.",
        REQUIRED_PROVINCES - 1
    )
}

fn title() -> Text {
    text("Crown of Tides")
        .font_family(SERIF)
        .text_size(px(29.))
        .text_color(rgb(TEXT_GOLD))
}

fn campaign(board: Board, s: &Reign) -> View {
    let width = (window().width.0 - 24.).min(1250.);
    let wide = width >= 894.;
    let side = if wide {
        (width * 0.31).max(331.)
    } else {
        width.min(670.)
    };
    let span = if wide {
        (width - side - 16.).min(((window().height.0 - 173.) / 0.75).max(500.))
    } else {
        side
    };
    let mut columns = view().gap_3();
    let mut aside = view().gap_2().w(px(side));
    if wide {
        columns = columns.flex_row();
    }
    let chart = chart::panel(board, s, span);
    let tab = board.tab.get();
    if s.outcome().is_some() && tab != Tab::Guide {
        aside = aside.child(report::finale(board, s));
    } else {
        aside = aside.child(tabs(board, tab));
        aside = aside.child(match tab {
            Tab::Orders => orders::province(board, s),
            Tab::Council => orders::council(board, s),
            Tab::Report => report::news(board, s),
            Tab::Guide | Tab::Replace => report::guide(board, s),
        });
    }
    aside = aside.child(notice(board.ctrl));
    let page_width = if wide { span + side + 12. } else { side };
    view()
        .w(px(page_width))
        .gap_2()
        .child(header(board, s))
        .child(columns.child(chart).child(aside))
}

fn header(board: Board, s: &Reign) -> View {
    let bank = format!(
        "{} coins  ·  +{} next season",
        s.treasury().0,
        s.revenue().0
    );
    let season = format!(
        "Season {} / {SEASONS}  ·  {}",
        s.season(),
        s.opening().age().label()
    );
    let mut row = view().flex_row().items_center().gap_3().flex_wrap();
    if window().width.0 > 850. {
        row = row.child(sprite(Sprite::COMPASS, 48.));
    }
    row.child(title())
        .child(view().flex_1())
        .child(
            view()
                .gap_1()
                .child(text(season).text_sm().text_color(rgb(TEXT_MAIN)))
                .child(text(bank).text_sm().text_color(rgb(TEXT_GOLD))),
        )
        .child(view().flex_row().w(px(110.)).child(button(
            "Main menu",
            Emphasis::Secondary,
            move || board.ctrl.dispatch(Action::Leave),
        )))
}

fn tabs(board: Board, tab: Tab) -> View {
    let mut tabs = view().flex_row().gap_1().w_full();
    for (page, label) in [
        (Tab::Orders, "Orders"),
        (Tab::Council, "Council"),
        (Tab::Report, "News"),
        (Tab::Guide, "Rules"),
    ] {
        let active = page == tab;
        tabs = tabs.child(
            view()
                .flex_1()
                .h(px(40.))
                .items_center()
                .justify_center()
                .rounded_sm()
                .border_1()
                .border_color(rgb(if active { TEXT_GOLD } else { EDGE }))
                .bg(rgb(if active { BG_SECONDARY } else { BG_PANEL }))
                .cursor_pointer()
                .hover(|s| s.border_color(rgb(TEXT_GOLD)))
                .on_press(move || {
                    board.ctrl.notice.set(None);
                    board.tab.set(page);
                })
                .child(text(label).text_sm().text_color(rgb(if active {
                    TEXT_GOLD
                } else {
                    TEXT_MAIN
                }))),
        );
    }
    tabs
}

fn panel() -> View {
    view()
        .rounded_sm()
        .bg(rgba(0x071a1ff5))
        .border_1()
        .border_color(rgb(EDGE))
        .p_3()
        .gap_2()
}

fn label(s: &Reign, house: House) -> &'static str {
    match house {
        House::Player => "You",
        House::Rival(_) => s.nation(house).spec().name,
    }
}
