mod parchment;
mod shore;

use crate::{faction_color, overview::grain};
use rise_core::{FactionId, Terrain, World};
use shore::Shore;

const TILE: i32 = 10;

#[derive(Default)]
struct Ink {
    shore: Shore,
    slopes: String,
    crowns: String,
    woods: String,
    canopy: String,
    bridges: String,
}

impl Ink {
    fn survey(world: &World) -> Self {
        let map = &world.map;
        let mut ink = Self::default();
        for y in 0..map.height {
            for x in 0..map.width {
                let tile = map.terrain_at(x, y);
                if tile.is_land() {
                    ink.shore.trace(map, x, y);
                }
                match tile {
                    Terrain::Forest => ink.tree(x, y),
                    Terrain::Hill => ink.peak(x, y),
                    Terrain::Bridge => ink.bridges.push_str(&format!(
                        "M{} {}h{TILE}v{TILE}h-{TILE}Z",
                        x * TILE,
                        y * TILE
                    )),
                    Terrain::Water | Terrain::Grass => {}
                }
            }
        }
        ink
    }

    fn tree(&mut self, u: i32, v: i32) {
        let x = u * TILE + TILE / 2 + i32::from(grain(u, v)) / 3;
        let y = v * TILE + 8 + i32::from(grain(v, u)) / 4;
        let h = 12 + i32::from(grain(u + v, v)) / 3;
        self.woods.push_str(&format!(
            "M{x} {}l6 10 -2 -1 3 4 -6 1v2h-2v-2l-5 -1 3 -4 -2 1Z",
            y - h
        ));
        self.canopy
            .push_str(&format!("M{x} {}l-4 8 3 -2 -3 5 5 -1Z", y - h + 1));
    }

    fn peak(&mut self, u: i32, v: i32) {
        let x = u * TILE + TILE / 2 + i32::from(grain(u, v)) / 4;
        let y = v * TILE + TILE / 2 - 10 + i32::from(grain(v, u)) / 2;
        self.slopes
            .push_str(&format!("M{x} {y}l5 6 6 10 -8 1 -4 -2 -8 1Z"));
        self.crowns
            .push_str(&format!("M{x} {y}l6 9 -5 -3 -2 5 -1 -3 -5 5Z"));
    }

    fn draw(self) -> String {
        let coast = self.shore.path();
        let mut svg = format!(
            r##"<g stroke-linejoin="round" fill-rule="evenodd">
            <defs><path id="shore" d="{coast}"/></defs>
            <use href="#shore" stroke="#25878e" stroke-width="28" opacity=".55"/>
            <use href="#shore" stroke="#68bfaf" stroke-width="14" opacity=".8"/>
            <use href="#shore" stroke="#f2e1b0" stroke-width="7"/>
            <path d="{coast}" fill="url(#fields)" stroke="#edcc8b" stroke-width="4"/>
            <use href="#shore" fill="url(#pastures)" stroke="#5c5b34" stroke-width="1.2" />
            </g>"##
        );
        if !self.woods.is_empty() {
            svg.push_str(&format!(r##"<path id="trees" d="{}" fill="#214d42"/><use href="#trees" stroke="#15392b" stroke-width="8" opacity=".18" stroke-linejoin="round"/><path d="{}" fill="#79a05a"/>"##, self.woods, self.canopy));
        }
        if !self.slopes.is_empty() {
            svg.push_str(&format!(r##"<path id="hills" d="{}" fill="#735a3d"/><use href="#hills" stroke="#63381c" stroke-width="8" opacity=".16" stroke-linejoin="round"/><path d="{}" fill="#fff1c2"/>"##, self.slopes, self.crowns));
        }
        if !self.bridges.is_empty() {
            svg.push_str(&format!(
                r##"<path fill="url(#planks)" stroke="#744320" stroke-width=".75" d="{}"/>"##,
                self.bridges
            ));
        }
        svg
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpeningPin {
    pub owner: FactionId,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl OpeningPin {
    pub fn seats(world: &World) -> impl Iterator<Item = Self> + '_ {
        world
            .buildings
            .values()
            .filter(|b| world.is_capital(b.id))
            .map(|city| Self {
                owner: city.owner,
                x: city.tile.0 * TILE + TILE / 2,
                y: city.tile.1 * TILE + TILE / 2,
                width: world.map.width * TILE,
                height: world.map.height * TILE,
            })
    }

    pub fn center(self, span: f32) -> (f32, f32) {
        (
            self.x as f32 / self.width as f32 * span,
            self.y as f32 / self.height as f32 * span,
        )
    }
}

fn standard(id: FactionId, x: i32, y: i32, scale: f32) -> String {
    let tint = faction_color(id);
    let number = id.seat_number();
    let ring = "#f9edd6";
    format!(
        r##"<g transform="translate({x} {y}) scale({scale})"><circle cx="1" cy="4" r="26" fill="#102329" opacity=".64"/><circle r="25" fill="{ring}" stroke="#132b2d" stroke-width="3"/><circle r="20" fill="{tint}"/><circle r="15" fill="#101d24" opacity=".7"/><text x="0" y="9" fill="#fff" text-anchor="middle" font-family="sans-serif" font-weight="bold" font-size="25">{number}</text></g>"##
    )
}

/// Full terrain and opening positions for the pre-match lobby.
pub fn opening_svg(world: &World) -> String {
    let (width, height) = (world.map.width * TILE, world.map.height * TILE);
    let mut image = parchment::backdrop(world.settings().landscape, width, height);
    image.push_str(&Ink::survey(world).draw());
    for pin in OpeningPin::seats(world) {
        image.push_str(&standard(pin.owner, pin.x, pin.y, width as f32 / 580.));
    }
    image.push_str("</svg>");
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{
        Nation,
        sim::{Landscape, Opening, Skirmish},
    };

    #[test]
    fn map_seat_buttons_use_the_same_capitals_at_every_size() {
        for count in 2..=8 {
            let names = vec!["Player"; count];
            let world = World::new_skirmish(9, &names);
            assert_eq!(OpeningPin::seats(&world).count(), count);
            for pin in OpeningPin::seats(&world) {
                let home = world
                    .buildings
                    .values()
                    .find(|b| b.owner == pin.owner && world.is_capital(b.id))
                    .unwrap();
                for width in [232., 274., 326.] {
                    let (x, y) = pin.center(width);
                    assert_eq!(
                        (
                            (x / width * world.map.width as f32) as i32,
                            (y / width * world.map.height as f32) as i32
                        ),
                        home.tile
                    );
                }
            }
        }
    }

    #[test]
    fn shoreline_strokes_leave_the_interior_of_a_plain_clear() {
        let mut w = World::new_skirmish(5, &["A", "B"]);
        w.map = rise_core::Map::new(3, 3);
        w.buildings.clear();
        let chart = opening_svg(&w);
        let shore = chart
            .split("<path ")
            .find(|path| path.contains(r##"stroke="#edcc8b""##))
            .unwrap();
        assert!(!shore.contains("M0 10h30"));
        assert!(!shore.contains("M10 10h10"));
        assert!(shore.contains("M0 0"));
    }

    #[test]
    fn an_inland_lake_and_diagonally_touching_islands_keep_their_own_shores() {
        let mut world = World::new_skirmish(9, &["A", "B"]);
        world.buildings.clear();
        world.map = rise_core::Map::new(5, 5);
        let draw = |w: &World| {
            let svg = opening_svg(w);
            let path = svg
                .split_once(r#"<path id="shore" d=""#)
                .unwrap()
                .1
                .split_once('"')
                .unwrap()
                .0;
            (path.matches('M').count(), path.matches('Z').count())
        };
        assert_eq!(draw(&world), (1, 1));
        world.map.tiles[12] = Terrain::Water;
        assert_eq!(draw(&world), (2, 2));
        world.map.tiles.fill(Terrain::Water);
        for index in [6, 12, 18] {
            world.map.tiles[index] = Terrain::Grass;
        }
        assert_eq!(draw(&world), (3, 3));
        world.map.tiles[7] = Terrain::Bridge;
        assert_eq!(draw(&world), (3, 3));
        assert!(opening_svg(&world).contains("url(#planks)"));
    }

    #[test]
    fn the_chart_displays_actual_capitals_without_rendering_names_or_deposits() {
        let draw = |seed| {
            World::new_game(
                seed,
                &[
                    ("<guest>", Nation::China),
                    ("B", Nation::Rome),
                    ("C", Nation::Egypt),
                ],
                Skirmish::new(Landscape::Riverlands, Opening::Ancient),
            )
        };
        let w = draw(17);
        let svg = opening_svg(&w);
        assert_eq!(svg.matches("<text ").count(), w.factions.len());
        assert!(!svg.contains("<guest>"));
        assert!(svg.contains("#bf7734"));
        for b in w.buildings.values().filter(|b| w.is_capital(b.id)) {
            let (x, y) = b.tile;
            assert!(svg.contains(&format!("translate({} {})", x * 10 + 5, y * 10 + 5)));
        }
        assert!(svg == opening_svg(&w.rematch()));
        assert!(svg != opening_svg(&draw(18)));
    }
}
