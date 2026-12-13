use super::{Menu, Page, divider};
use crate::campaign::{Brief, best, medal, objective_title, recommended};
use crate::game::{Action, Solo};
use crate::ui::style::{
    BG_PANEL, BG_SECONDARY, EDGE, Emphasis, SERIF, TEXT_GOLD, TEXT_MAIN, TEXT_MUTED, button,
    caption, sprite,
};
use nsh_core::prelude::*;
use rise_core::sim::Chapter;
use rise_render::art::Sprite;

fn chapter_tabs(selected: Signal<Chapter>) -> impl IntoElement {
    let mut chapters = view().key("chapter-list").flex_row().gap_1();
    const NUMBERS: [&str; Chapter::ALL.len()] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];
    for (chapter, number) in Chapter::ALL.into_iter().zip(NUMBERS) {
        let played = best(chapter).is_some();
        chapters = chapters.child(
            view()
                .flex_1()
                .h(px(46.))
                .items_center()
                .justify_center()
                .border_1()
                .rounded_sm()
                .bg(move || {
                    rgb(if selected.get() == chapter {
                        BG_SECONDARY
                    } else {
                        BG_PANEL
                    })
                })
                .border_color(move || {
                    rgb(if selected.get() == chapter {
                        TEXT_GOLD
                    } else {
                        EDGE
                    })
                })
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x255750)))
                .on_press(move || selected.set(chapter))
                .child(
                    text(number)
                        .font_family(SERIF)
                        .text_lg()
                        .text_color(rgb(if played { TEXT_GOLD } else { TEXT_MAIN })),
                )
                .child(when(
                    move || played,
                    || view().w(px(10.)).h(px(2.)).bg(rgb(TEXT_GOLD)),
                )),
        );
    }
    chapters
}

pub(super) fn page(menu: Menu) -> impl IntoElement {
    let selected = signal(recommended());
    view()
        .key("campaign")
        .gap_3()
        .child(divider("THE AMBER SEA"))
        .child(chapter_tabs(selected))
        .child(dynamic(move || chapter_card(selected.get())))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(button("Back", Emphasis::Secondary, move || {
                    menu.page.set(Page::Play)
                }))
                .child(button("Play chapter", Emphasis::Primary, move || {
                    menu.ctrl.dispatch(Action::StartSolo {
                        name: menu.player(),
                        setup: Solo::Campaign(selected.get()),
                    });
                })),
        )
}

fn chapter_icon(chapter: Chapter) -> Sprite {
    match chapter {
        Chapter::Landfall => Sprite::resource(rise_core::ResourceKind::Food),
        Chapter::Crossroads => Sprite::resource(rise_core::ResourceKind::Wealth),
        Chapter::Lifeline => {
            Sprite::unit(rise_core::UnitKind::TradeShip, rise_core::Age::Classical)
        }
        Chapter::Bridgehead => {
            Sprite::building(rise_core::BuildingKind::Fort, rise_core::Age::Industrial)
        }
        Chapter::LongWatch => Sprite::FLAG,
        Chapter::Foundries => Sprite::resource(rise_core::ResourceKind::Metal),
        Chapter::Reckoning => Sprite::MONUMENT,
        Chapter::Assembly => Sprite::VICTORY,
    }
}

fn chapter_card(chapter: Chapter) -> impl IntoElement {
    let spec = chapter.scenario();
    let brief = Brief::for_chapter(chapter);
    let mut card = view()
        .p_4()
        .gap_3()
        .bg(rgba(0x0b2428e5))
        .border_1()
        .border_color(rgb(EDGE))
        .child(
            view()
                .flex_row()
                .gap_3()
                .items_center()
                .child(sprite(chapter_icon(chapter), 50.))
                .child(
                    view()
                        .flex_1()
                        .gap_1()
                        .child(
                            text(brief.title)
                                .font_family(SERIF)
                                .text_size(px(25.))
                                .text_color(rgb(TEXT_GOLD)),
                        )
                        .child(
                            text(format!(
                                "{}  ·  {}  ·  {}",
                                spec.nations[0].spec().name,
                                spec.settings.opening.age().label(),
                                spec.difficulty.label()
                            ))
                            .text_xs()
                            .text_color(rgb(TEXT_MUTED)),
                        ),
                ),
        )
        .child(text(brief.story).text_sm().text_color(rgb(TEXT_MAIN)))
        .child(caption("OBJECTIVES"));
    if spec.objectives.is_empty() {
        card = card.child(
            text("Win against five veteran rivals.")
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        );
    }
    for &goal in spec.objectives {
        card = card.child(
            text(format!("◆   {}", objective_title(goal)))
                .text_sm()
                .text_color(rgb(TEXT_MAIN)),
        );
    }
    let result = best(chapter).map_or_else(
        || format!("Gold medal within {} minutes", spec.gold_minutes),
        |tick| format!("Best finish  ·  {}", medal(chapter, tick)),
    );
    card.child(text(result).text_sm().text_color(rgb(TEXT_GOLD)))
}
