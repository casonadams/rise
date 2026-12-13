use super::{
    BG_PAGE, BG_SECONDARY, Board, EDGE, House, Province, Reign, Sprite, TEXT_GOLD, TEXT_MAIN,
    TEXT_MUTED, label, sprite,
};
use crate::ui::style::accent;
use nsh_core::{element::ImageSrc, prelude::*};
use rise_core::{Age, BuildingKind, FactionId, crown::Yield};
use rise_render::crown::{Chart, routes_svg};

pub(super) fn color(house: House) -> u32 {
    accent(FactionId(house.index() as u8))
}

pub(super) fn badge(s: &Reign, p: Province) -> Sprite {
    if let Some(ruler) = s.ruler(p) {
        return Sprite::emblem(s.nation(ruler));
    }
    match p.spec().yield_kind {
        Yield::Port => Sprite::building(BuildingKind::Harbor, Age::Classical),
        Yield::Capital(house) => Sprite::emblem(s.nation(house)),
        Yield::Crown => Sprite::VICTORY,
        Yield::Stores(kind, _) => Sprite::resource(kind),
    }
}

pub(super) fn panel(board: Board, s: &Reign, span: f32) -> View {
    let layout = Chart::fit(span);
    let chosen = board.selected.get();
    let mut chart = view()
        .w(px(layout.width()))
        .h(px(layout.height()))
        .bg(rgb(BG_PAGE))
        .child(
            native("rise.crown")
                .key("province-chart")
                .absolute()
                .inset_0(),
        )
        .child(
            svg(ImageSrc::svg_markup(&routes_svg(s, chosen)))
                .absolute()
                .inset_0()
                .w_full()
                .h_full(),
        );
    for p in Province::ALL {
        chart = chart.child(target(board, s, p, layout));
    }
    let mut row = view().flex_row().gap_1();
    for house in House::ALL {
        row = row.child(standing(s, house, span));
    }
    view().w(px(span)).gap_2().child(chart).child(row)
}

fn target(board: Board, s: &Reign, place: Province, layout: Chart) -> View {
    let (x, y) = layout.point(place);
    let d = layout.marker();
    let chosen = board.selected.get() == place;
    let mut token = view()
        .absolute()
        .left(px(x - d * 0.5))
        .top(px(y - d * 0.5))
        .w(px(d))
        .h(px(d))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded_full()
        .hover(|s| s.opacity(0.8));
    if chosen {
        token = token.child(
            view()
                .absolute()
                .inset(px(-5.))
                .rounded_full()
                .border_2()
                .border_color(rgb(0xffed9e))
                .bg(rgba(0x140e06a0)),
        );
    }
    token = token.child(marker(s, place, d, chosen));
    let token = annotate(token, s, place, layout, chosen);
    token.on_press(move || board.pick(place))
}

fn marker(s: &Reign, place: Province, d: f32, chosen: bool) -> View {
    let slate = s.ruler(place).map_or(0x765732, color);
    view()
        .w(px(d))
        .h(px(d))
        .rounded_full()
        .items_center()
        .justify_center()
        .border_2()
        .border_color(rgb(if chosen { 0xffdf83 } else { 0xf6ebcc }))
        .bg(rgb(slate))
        .child(
            view()
                .w(px(d - 8.))
                .h(px(d - 8.))
                .bg(rgba(0x05151bc8))
                .rounded_full()
                .items_center()
                .justify_center()
                .child(sprite(badge(s, place), d - 9.)),
        )
}

fn annotate(mut token: View, s: &Reign, place: Province, layout: Chart, chosen: bool) -> View {
    let d = layout.marker();
    if layout.width() > 524. {
        let tint = if chosen { TEXT_GOLD } else { TEXT_MAIN };
        token = token.child(
            view()
                .absolute()
                .top(px(d - 1.))
                .left(px(d * 0.5 - 48.))
                .w(px(96.))
                .items_center()
                .child(
                    view().px_1().rounded_sm().bg(rgba(0x071921ef)).child(
                        text(place.spec().name)
                            .text_size(px(12.))
                            .text_color(rgb(tint)),
                    ),
                ),
        );
    }
    if s.fortified(place) || s.threat(place).is_some() {
        let (mark, ink) = if s.fortified(place) {
            ("+", 0x166c66)
        } else {
            ("!", 0xb63d2a)
        };
        token = token.child(
            view()
                .absolute()
                .top(px(-3.))
                .right(px(-4.))
                .h(px(18.))
                .w(px(18.))
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(rgb(ink))
                .border_1()
                .border_color(rgb(TEXT_GOLD))
                .child(
                    text(mark)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(TEXT_MAIN)),
                ),
        );
    }
    token
}

fn standing(s: &Reign, house: House, span: f32) -> View {
    let mut item = view()
        .flex_1()
        .flex_row()
        .items_center()
        .gap_2()
        .p_2()
        .rounded_sm()
        .bg(rgb(BG_SECONDARY))
        .border_1()
        .border_color(rgb(EDGE));
    if span > 550. {
        item = item.child(sprite(Sprite::emblem(s.nation(house)), 38.));
    }
    let count = s.provinces(house).count();
    let name = if house == House::Player && span > 550. {
        format!("You  ·  {}", s.nation(house).spec().name)
    } else {
        label(s, house).into()
    };
    let details = if span > 510. {
        format!("{count} held   ·   {} renown", s.renown(house))
    } else {
        format!("{} renown", s.renown(house))
    };
    item.child(
        view()
            .flex_1()
            .gap_1()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        view()
                            .w(px(8.))
                            .h(px(8.))
                            .bg(rgb(color(house)))
                            .rounded_full(),
                    )
                    .child(text(name).text_size(px(13.)).text_color(rgb(TEXT_MAIN))),
            )
            .child(text(details).text_size(px(12.)).text_color(rgb(TEXT_MUTED))),
    )
}
