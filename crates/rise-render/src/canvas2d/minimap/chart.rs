use super::{IsoCamera, faction_color};
use crate::canvas2d::picture::Picture;
use crate::presentation::Identity;
use crate::{MapMode, canvas2d::ground, overview::Survey};
use rise_core::{FactionId, World};
use std::cell::RefCell;
use wasm_bindgen::{Clamped, JsValue};
use web_sys::{CanvasRenderingContext2d as Context, Document, HtmlCanvasElement, ImageData};

pub(in crate::canvas2d) struct Chart {
    canvas: HtmlCanvasElement,
    brush: Context,
    silk: Picture,
    visible: RefCell<Option<Survey>>,
}

impl Chart {
    pub(in crate::canvas2d) fn new(document: &Document) -> Option<Self> {
        let (canvas, brush) = ground::surface(document, 1, 1)?;
        let silk = Picture::new("art/chart.webp")?;
        Some(Self {
            canvas,
            brush,
            silk,
            visible: RefCell::default(),
        })
    }

    pub(super) fn paint(
        &self,
        ctx: &Context,
        world: &World,
        viewer: FactionId,
        mode: MapMode,
        size: f64,
    ) -> Result<(), JsValue> {
        if let Some((silk, _)) = self.silk.get() {
            ctx.draw_image_with_html_image_element_and_dw_and_dh(silk, 0., 0., size, size)?;
        }
        let survey = Survey::new(world, viewer, mode);
        if self.visible.borrow().as_ref() != Some(&survey) {
            let (w, h) = survey.size();
            if self.canvas.width() != w || self.canvas.height() != h {
                self.canvas.set_width(w);
                self.canvas.set_height(h);
            }
            let pixels = survey.pixels();
            let image = ImageData::new_with_u8_clamped_array(Clamped(&pixels), w)?;
            self.brush.put_image_data(&image, 0., 0.)?;
            *self.visible.borrow_mut() = Some(survey);
        }
        ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&self.canvas, 0., 0., size, size)
    }

    pub(super) fn table(
        &self,
        ctx: &Context,
        cam: &IsoCamera,
        world: &World,
        viewer: FactionId,
        identity: Identity,
    ) {
        let (w, h) = (f64::from(cam.viewport_w), f64::from(cam.viewport_h));
        ctx.set_fill_style_str("#061b21");
        ctx.fill_rect(0., 0., w, h);
        if let Some((silk, _)) = self.silk.get() {
            let side = w.max(h);
            ctx.set_global_alpha(0.18);
            if let Err(error) = ctx.draw_image_with_html_image_element_and_dw_and_dh(
                silk,
                (w - side) * 0.5,
                (h - side) * 0.5,
                side,
                side,
            ) {
                web_sys::console::error_1(&error);
            }
            ctx.set_global_alpha(1.);
        }
        let (x, y, side) = cam.minimap_bounds();
        coordinates(ctx, f64::from(x), f64::from(y), f64::from(side));
        if x >= 202. && h >= 310. {
            let margin = (f64::from(x) - 174.) * 0.5;
            nations(ctx, world, viewer, margin, h, identity);
            key(ctx, world, cam.map, w - margin - 174., h);
        }
    }
}

fn coordinates(ctx: &Context, x: f64, y: f64, size: f64) {
    if size < 300. {
        return;
    }
    ctx.set_font("11px sans-serif");
    ctx.set_text_align("center");
    ctx.set_fill_style_str("#b5ac86");
    for (i, letter) in "ABCDEFGH".chars().enumerate() {
        let mid = (i as f64 + 0.5) * size / 8.;
        label(ctx, &letter.to_string(), x + mid, y - 7.);
        label(ctx, &(i + 1).to_string(), x - 12., y + mid + 4.);
    }
}

fn heading(ctx: &Context, text: &str, x: f64, y: f64) {
    ctx.set_text_align("left");
    ctx.set_font("bold 21px Georgia, serif");
    ctx.set_fill_style_str("#f8d895");
    label(ctx, text, x, y);
    ctx.set_fill_style_str("#866f4b");
    ctx.fill_rect(x, y + 12., 174., 1.);
}

fn nations(
    ctx: &Context,
    world: &World,
    viewer: FactionId,
    x: f64,
    height: f64,
    identity: Identity,
) {
    let entries = world.factions.len() as f64;
    let slot = ((height - 90.) / entries).clamp(25., 58.);
    let mut y = (height - entries * slot) * 0.5;
    heading(ctx, "Territory", x, y - 10.);
    y += 31.;
    for (&id, faction) in &world.factions {
        ctx.set_global_alpha(if faction.defeated { 0.45 } else { 1. });
        if identity == Identity::Numbered {
            super::super::standards::number(ctx, id, ((x + 4.) as f32, (y - 5.) as f32), 1.08);
        } else {
            ctx.set_fill_style_str(&faction_color(id));
            ctx.fill_rect(x, y - 10., 10., 10.);
        }
        let mark = if viewer == id { "★ " } else { "" };
        let name = format!("{mark}{}", faction.nation.spec().name);
        ctx.set_font("bold 14px Georgia, serif");
        ctx.set_fill_style_str("#fff2d5");
        ctx.set_text_align("left");
        label(ctx, &name, x + 18., y);
        ctx.set_text_align("right");
        label(
            ctx,
            &format!("{}%", world.territory_percent(id)),
            x + 174.,
            y,
        );
        if slot > 39. {
            let suffix = alignment(world, viewer, id);
            ctx.set_text_align("left");
            ctx.set_font("12px sans-serif");
            ctx.set_fill_style_str("#acc9c6");
            label(
                ctx,
                &format!("{suffix} · {}", faction.age.label()),
                x + 18.,
                y + 18.,
            );
        }
        y += slot;
    }
    ctx.set_global_alpha(1.);
}

fn alignment(world: &World, viewer: FactionId, id: FactionId) -> &'static str {
    if world.factions[&id].defeated {
        "Defeated"
    } else if viewer == id {
        "You"
    } else if world.allied(id, viewer) {
        "Ally"
    } else {
        "Rival"
    }
}

fn key(ctx: &Context, world: &World, mode: MapMode, x: f64, height: f64) {
    use crate::overview::Feature;
    let items: &[(&str, &str, &str)] = match mode {
        MapMode::Territory | MapMode::Request(_) | MapMode::Inset => &[
            ("#f8d279", "★", "Capital"),
            ("#f1ece3", "◆", "Settlement"),
            ("#92d1ea", "●", "Unit"),
            ("#f7a63a", "■", "Contested"),
            ("#fffadd", "◇", "Field of view"),
        ],
        MapMode::Trade(_) => &[
            (super::routes::LAND, "◆", "City"),
            (super::routes::SHIPPING, "⚓", "Harbor"),
            (super::routes::ROAD, "═", "Trade road"),
            (super::routes::ACTIVE, "━", "Current route"),
            (super::routes::PREVIEW, "┄", "Proposed route"),
            ("#ff9568", "┄", "Unavailable"),
            ("#fffade", "●", "Carrier"),
        ],
        MapMode::Resources => &[
            (Feature::CACHE, "◎", "Scout cache"),
            (Feature::SURVEYED, "◎", "Surveyed site"),
            (Feature::RARE, "●", "Rare good"),
            (Feature::DEPOSIT, "●", "Deposit"),
            (Feature::OIL, "●", "Oil field"),
            (Feature::SHOAL, "●", "Fishing shoal"),
            ("#ffe29c", "★", "Capital"),
        ],
    };
    let spacing = ((height - 80.) / items.len() as f64).min(37.);
    let y = (height - spacing * (items.len() - 1) as f64 - 35.) * 0.5;
    heading(ctx, world.settings().landscape.label(), x, y);
    for (i, (color, sign, name)) in items.iter().copied().enumerate() {
        let line = y + 43. + i as f64 * spacing;
        ctx.set_fill_style_str(color);
        ctx.set_font("bold 16px Georgia, serif");
        label(ctx, sign, x, line);
        ctx.set_font("14px sans-serif");
        ctx.set_fill_style_str("#cee2da");
        label(ctx, name, x + 25., line);
    }
}

pub(super) fn label(ctx: &Context, text: &str, x: f64, y: f64) {
    if let Err(error) = ctx.fill_text(text, x, y) {
        web_sys::console::error_1(&error);
    }
}
