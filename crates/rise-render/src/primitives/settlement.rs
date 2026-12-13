use super::{Mesh, ROOF_GOLD, Rgb, STONE, STONE_DARK, SurfacePaint, TEAM, Vec3, WHEAT, WOOD, cube};
use crate::mesh::horizontal_corners;

const TILE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(187, 85, 52));
const TILE_EDGE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(135, 58, 40));
const WOOD_DARK: SurfacePaint = SurfacePaint::Fixed(Rgb::new(93, 62, 42));

pub(super) fn city() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 1.02, 0.0, 0.12, 0.82, STONE_DARK);
    cube(&mut m, 0.77, 0.12, 0.83, 0.58, STONE);
    cube(&mut m, 0.81, 0.79, 0.88, 0.62, ROOF_GOLD);
    tiled_gable(&mut m, Vec3::new(0.0, 0.88, 0.0), 0.85, 0.66, 0.49);
    block(&mut m, [-0.91, -0.48], [0.12, 0.58], [-0.55, -0.12], STONE);
    tiled_gable(&mut m, Vec3::new(-0.695, 0.58, -0.335), 0.25, 0.26, 0.22);
    block(&mut m, [0.43, 0.91], [0.12, 0.64], [0.13, 0.54], STONE);
    tiled_gable(&mut m, Vec3::new(0.67, 0.64, 0.335), 0.28, 0.25, 0.24);
    for (x, z, h) in [(-0.7, 0.44, 1.02), (0.66, -0.4, 1.46)] {
        block(
            &mut m,
            [x - 0.23, x + 0.23],
            [0.1, h],
            [z - 0.23, z + 0.23],
            STONE,
        );
        m.add_pyramid(Vec3::new(x, h, z), 0.3, 0.44, TEAM);
        block(
            &mut m,
            [x - 0.26, x + 0.26],
            [h - 0.08, h],
            [z - 0.26, z + 0.26],
            ROOF_GOLD,
        );
    }
    block(&mut m, [-0.16, 0.16], [0.12, 0.66], [0.58, 0.6], WOOD);
    block(&mut m, [-0.12, 0.12], [0.87, 1.16], [0.59, 0.62], TEAM);
    block(&mut m, [-0.2, 0.2], [0.12, 0.16], [0.6, 0.76], STONE_DARK);
    banner(&mut m, 0.68, 0.57, 0.75, 1.22);
    banner(&mut m, -0.68, 0.57, 0.68, 1.12);
    m
}

pub(super) fn mine() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.56, 0.0, 0.55, 0.48, super::ORE);
    cube(&mut m, 0.22, 0.55, 0.82, 0.2, TEAM);
    m
}

pub(super) fn market() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.62, 0.0, 0.16, 0.52, STONE);
    cube(&mut m, 0.48, 0.16, 0.5, 0.34, WOOD);
    m.add_pyramid(Vec3::new(0.0, 0.5, 0.0), 0.52, 0.32, TEAM);
    m
}

pub(super) fn wonder() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.78, 0.0, 0.18, 0.72, STONE);
    m.add_pyramid(Vec3::new(0.0, 0.18, 0.0), 0.76, 1.55, ROOF_GOLD);
    m.add_pyramid(Vec3::new(0.0, 1.5, 0.0), 0.24, 0.34, TEAM);
    m
}

pub(super) fn fort() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.96, 0.0, 0.73, 0.96, STONE_DARK);
    cube(&mut m, 0.62, 0.73, 1.19, 0.62, STONE);
    for x in [-0.82, 0.82] {
        for z in [-0.82, 0.82] {
            block(
                &mut m,
                [x - 0.25, x + 0.25],
                [0.0, 1.28],
                [z - 0.25, z + 0.25],
                STONE,
            );
            block(
                &mut m,
                [x - 0.31, x + 0.31],
                [1.2, 1.4],
                [z - 0.31, z + 0.31],
                STONE_DARK,
            );
            banner(&mut m, x, z, 1.4, 1.96);
        }
    }
    block(&mut m, [-0.24, 0.24], [0.0, 0.58], [0.96, 0.99], WOOD_DARK);
    m
}

pub(super) fn oil_well() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.72, 0.0, 0.14, 0.63, STONE_DARK);
    for stage in 0..5 {
        let w = 0.4 - 0.06 * stage as f32;
        let y = 0.14 + 0.37 * stage as f32;
        for x in [-w, w] {
            for z in [-w, w] {
                block(
                    &mut m,
                    [x - 0.05, x + 0.05],
                    [y, y + 0.37],
                    [z - 0.05, z + 0.05],
                    WOOD_DARK,
                );
            }
        }
        cube(&mut m, w + 0.08, y + 0.32, y + 0.37, w + 0.08, WOOD);
    }
    banner(&mut m, 0.12, 0.12, 1.94, 2.36);
    m
}

pub(super) fn watchtower() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.42, 0.0, 0.12, 0.42, STONE_DARK);
    cube(&mut m, 0.32, 0.12, 0.92, 0.32, STONE);
    cube(&mut m, 0.44, 0.92, 1.04, 0.44, WOOD_DARK);
    for (x, z) in [(-0.34, -0.34), (-0.34, 0.34), (0.34, -0.34), (0.34, 0.34)] {
        block(
            &mut m,
            [x - 0.05, x + 0.05],
            [1.04, 1.4],
            [z - 0.05, z + 0.05],
            WOOD,
        );
    }
    tiled_gable(&mut m, Vec3::new(0.0, 1.4, 0.0), 0.49, 0.49, 0.24);
    block(&mut m, [-0.12, 0.12], [0.48, 0.76], [0.321, 0.34], TEAM);
    m
}

pub(super) fn barracks() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.7, 0.0, 0.1, 0.58, STONE_DARK);
    cube(&mut m, 0.61, 0.1, 0.68, 0.48, STONE);
    block(
        &mut m,
        [-0.68, -0.42],
        [0.1, 0.94],
        [-0.49, -0.18],
        STONE_DARK,
    );
    block(
        &mut m,
        [0.42, 0.68],
        [0.1, 0.94],
        [-0.49, -0.18],
        STONE_DARK,
    );
    for x in [-0.55, 0.55] {
        m.add_pyramid(Vec3::new(x, 0.94, -0.335), 0.19, 0.23, TEAM);
    }
    block(
        &mut m,
        [-0.66, 0.66],
        [0.64, 0.72],
        [-0.53, 0.53],
        WOOD_DARK,
    );
    tiled_gable(&mut m, Vec3::new(0.0, 0.72, 0.0), 0.68, 0.55, 0.34);
    block(&mut m, [-0.16, 0.16], [0.1, 0.53], [0.48, 0.5], WOOD_DARK);
    for x in [-0.42, 0.42] {
        block(
            &mut m,
            [x - 0.09, x + 0.09],
            [0.32, 0.57],
            [0.48, 0.5],
            TEAM,
        );
    }
    banner(&mut m, 0.52, 0.52, 0.72, 1.2);
    m
}

pub(super) fn stable() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.7, 0.0, 0.1, 0.58, STONE_DARK);
    cube(&mut m, 0.62, 0.1, 0.55, 0.48, WOOD);
    tiled_gable(&mut m, Vec3::new(0.0, 0.55, 0.0), 0.69, 0.55, 0.3);
    for x in [-0.42, 0.0, 0.42] {
        block(
            &mut m,
            [x - 0.15, x + 0.15],
            [0.1, 0.46],
            [0.48, 0.5],
            WOOD_DARK,
        );
        block(
            &mut m,
            [x - 0.15, x + 0.15],
            [0.22, 0.26],
            [0.5, 0.52],
            WOOD,
        );
    }
    banner(&mut m, 0.57, 0.5, 0.55, 0.98);
    m
}

pub(super) fn siege_factory() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.7, 0.0, 0.1, 0.58, STONE_DARK);
    cube(&mut m, 0.61, 0.1, 0.78, 0.48, STONE);
    tiled_gable(&mut m, Vec3::new(0.0, 0.78, 0.0), 0.68, 0.55, 0.32);
    block(&mut m, [-0.26, 0.26], [0.1, 0.64], [0.48, 0.51], WOOD_DARK);
    for x in [-0.2, 0.0, 0.2] {
        block(
            &mut m,
            [x - 0.025, x + 0.025],
            [0.1, 0.64],
            [0.51, 0.53],
            WOOD,
        );
    }
    block(
        &mut m,
        [0.36, 0.53],
        [0.72, 1.28],
        [-0.3, -0.13],
        STONE_DARK,
    );
    block(&mut m, [0.33, 0.56], [1.22, 1.3], [-0.33, -0.1], STONE);
    banner(&mut m, -0.53, 0.5, 0.78, 1.2);
    m
}

pub(super) fn woodcutter() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.64, 0.0, 0.08, 0.55, WOOD_DARK);
    block(&mut m, [-0.52, 0.35], [0.08, 0.52], [-0.4, 0.35], WOOD);
    for x in [-0.5, 0.31] {
        block(&mut m, [x, x + 0.06], [0.08, 0.57], [0.35, 0.39], WOOD_DARK);
    }
    block(&mut m, [-0.22, 0.04], [0.08, 0.4], [0.35, 0.37], WOOD_DARK);
    tiled_gable(&mut m, Vec3::new(-0.085, 0.55, -0.025), 0.51, 0.45, 0.3);
    block(
        &mut m,
        [0.18, 0.32],
        [0.58, 0.9],
        [-0.28, -0.14],
        STONE_DARK,
    );
    for (y, z) in [(0.12, 0.08), (0.12, 0.25), (0.23, 0.16)] {
        block(&mut m, [0.4, 0.62], [y, y + 0.1], [z, z + 0.13], WOOD);
    }
    banner(&mut m, -0.47, 0.39, 0.51, 0.92);
    m
}

fn banner(m: &mut Mesh, x: f32, z: f32, bottom: f32, top: f32) {
    block(
        m,
        [x - 0.018, x + 0.018],
        [bottom, top],
        [z - 0.018, z + 0.018],
        WOOD_DARK,
    );
    m.push_tri(
        Vec3::new(x, top - 0.03, z),
        Vec3::new(x + 0.24, top - 0.1, z),
        Vec3::new(x, top - 0.22, z),
        TEAM,
    );
}

pub(super) fn granary() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.72, 0.0, 0.12, 0.64, STONE_DARK);
    for (x, z, h) in [
        (-0.35, -0.27, 1.1),
        (0.29, -0.26, 1.33),
        (-0.31, 0.34, 0.82),
    ] {
        let span = [x - 0.27, x + 0.27];
        let depth = [z - 0.26, z + 0.26];
        block(&mut m, span, [0.12, h], depth, STONE);
        for y in [0.2, h - 0.12] {
            block(
                &mut m,
                [x - 0.29, x + 0.29],
                [y, y + 0.06],
                [z - 0.28, z + 0.28],
                WOOD,
            );
        }
        m.add_pyramid(Vec3::new(x, h, z), 0.34, 0.37, ROOF_GOLD);
    }
    for x in [0.13, 0.34, 0.55] {
        block(
            &mut m,
            [x - 0.09, x + 0.09],
            [0.12, 0.38],
            [0.21, 0.51],
            WHEAT,
        );
    }
    banner(&mut m, 0.57, 0.08, 0.64, 1.23);
    m
}

pub(super) fn lumber_mill() -> Mesh {
    let mut m = woodcutter();
    for i in 0..12 {
        let (s, c) = (std::f32::consts::TAU * i as f32 / 12.0).sin_cos();
        let x = c * 0.38;
        let y = 0.49 + s * 0.38;
        block(
            &mut m,
            [x - 0.08, x + 0.08],
            [y - 0.08, y + 0.08],
            [0.41, 0.61],
            WOOD_DARK,
        );
    }
    block(&mut m, [-0.34, 0.34], [0.46, 0.52], [0.5, 0.6], WOOD);
    block(&mut m, [-0.04, 0.04], [0.16, 0.82], [0.5, 0.6], WOOD);
    m
}

pub(super) fn smelter() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.68, 0.0, 0.68, 0.51, STONE_DARK);
    tiled_gable(&mut m, Vec3::new(0.0, 0.68, 0.0), 0.74, 0.58, 0.34);
    for x in [-0.42, 0.42] {
        block(
            &mut m,
            [x - 0.14, x + 0.14],
            [0.7, 1.48],
            [-0.34, -0.07],
            TILE_EDGE,
        );
        block(
            &mut m,
            [x - 0.17, x + 0.17],
            [1.4, 1.55],
            [-0.37, -0.04],
            STONE_DARK,
        );
    }
    block(&mut m, [-0.3, 0.3], [0.04, 0.55], [0.51, 0.55], WOOD_DARK);
    block(&mut m, [-0.23, 0.23], [0.04, 0.45], [0.56, 0.58], ROOF_GOLD);
    banner(&mut m, 0.57, 0.51, 0.61, 1.11);
    m
}

pub(super) fn farm() -> Mesh {
    let mut m = crop_field();
    block(&mut m, [0.35, 0.93], [0.06, 0.61], [-0.62, 0.03], STONE);
    tiled_gable(&mut m, Vec3::new(0.64, 0.61, -0.29), 0.36, 0.4, 0.3);
    m
}

fn crop_field() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.91, 0.0, 0.06, 0.68, WOOD);
    block_row(
        &mut m,
        [-0.74, -0.53, -0.32, -0.11, 0.1, 0.31].map(|x| [x, x + 0.12]),
        [0.06, 0.19],
        [-0.56, 0.56],
        WHEAT,
    );
    m
}

pub(super) fn library() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 0.83, 0.0, 0.14, 0.72, STONE_DARK);
    cube(&mut m, 0.76, 0.14, 0.24, 0.65, STONE);
    block(&mut m, [-0.63, 0.63], [0.24, 1.02], [-0.58, 0.16], STONE);
    block_row(
        &mut m,
        [-0.59, -0.2, 0.2, 0.59].map(|x| [x - 0.06, x + 0.06]),
        [0.24, 1.02],
        [0.45, 0.58],
        STONE,
    );
    block(&mut m, [-0.13, 0.13], [0.35, 0.85], [0.17, 0.19], TEAM);
    cube(&mut m, 0.76, 1.02, 1.14, 0.64, ROOF_GOLD);
    tiled_gable(&mut m, Vec3::new(0.0, 1.14, 0.0), 0.8, 0.7, 0.34);
    m
}

fn block_row(
    m: &mut Mesh,
    spans: impl IntoIterator<Item = [f32; 2]>,
    y: [f32; 2],
    z: [f32; 2],
    paint: SurfacePaint,
) {
    for x in spans {
        block(m, x, y, z, paint);
    }
}

fn block(
    m: &mut Mesh,
    [x0, x1]: [f32; 2],
    [y0, y1]: [f32; 2],
    [z0, z1]: [f32; 2],
    paint: SurfacePaint,
) {
    m.add_box(Vec3::new(x0, y0, z0), Vec3::new(x1, y1, z1), paint);
}

fn tiled_gable(m: &mut Mesh, eave: Vec3, w: f32, d: f32, pitch: f32) {
    let [lb, rb, rf, lf] =
        horizontal_corners([eave.x - w, eave.x + w], eave.y, [eave.z - d, eave.z + d]);
    let ridge = |z| Vec3::new(eave.x, eave.y + pitch, z);
    let (peak_f, peak_b) = (ridge(lf.z), ridge(lb.z));
    m.push_tri(lf, rf, peak_f, STONE);
    m.push_tri(rb, lb, peak_b, STONE);
    m.push_quad(lf, peak_f, peak_b, lb, TILE);
    m.push_quad(rb, peak_b, peak_f, rf, TILE);
    // Narrow raised bands follow both roof slopes and read as rows of tiles.
    for row in 1..5 {
        let t = row as f32 / 5.0;
        let y = eave.y + pitch * t + 0.006;
        let dx = w * (1.0 - t);
        for x in [eave.x - dx, eave.x + dx] {
            let next_x = if x < eave.x { x + 0.012 } else { x - 0.012 };
            let next_y = y + pitch * 0.012 / w;
            m.push_quad(
                Vec3::new(x, y, eave.z - d),
                Vec3::new(next_x, next_y, eave.z - d),
                Vec3::new(next_x, next_y, eave.z + d),
                Vec3::new(x, y, eave.z + d),
                TILE_EDGE,
            );
        }
    }
}

pub(super) fn harbor() -> Mesh {
    let mut m = Mesh::default();
    for x in [-0.65, 0., 0.65] {
        for z in [-0.53, 0.53] {
            block(
                &mut m,
                [x - 0.04, x + 0.04],
                [0., 0.26],
                [z - 0.04, z + 0.04],
                WOOD_DARK,
            );
        }
    }
    cube(&mut m, 0.74, 0.12, 0.2, 0.58, WOOD);
    block(&mut m, [-0.64, 0.15], [0.2, 0.78], [-0.44, 0.28], STONE);
    tiled_gable(&mut m, Vec3::new(-0.245, 0.78, -0.08), 0.45, 0.41, 0.24);
    block(&mut m, [0.43, 0.5], [0.2, 0.9], [0.26, 0.33], WOOD_DARK);
    block(&mut m, [0.38, 0.89], [0.8, 0.87], [0.26, 0.33], TEAM);
    m
}

pub(super) fn airfield() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 1.0, 0., 0.1, 0.77, STONE_DARK);
    block(&mut m, [-0.88, 0.18], [0.1, 0.64], [-0.65, 0.27], STONE);
    tiled_gable(&mut m, Vec3::new(-0.35, 0.64, -0.19), 0.6, 0.52, 0.32);
    block(&mut m, [-0.76, 0.06], [0.1, 0.55], [0.26, 0.28], WOOD_DARK);
    block(&mut m, [0.32, 0.71], [0.1, 1.21], [-0.53, -0.14], STONE);
    for (y, paint) in [(1.0, TEAM), (1.23, ROOF_GOLD)] {
        block(&mut m, [0.21, 0.82], [y, y + 0.09], [-0.64, -0.03], paint);
    }
    for x in [-0.75, -0.25, 0.25, 0.75] {
        block(&mut m, [x - 0.1, x + 0.1], [0.1, 0.12], [0.54, 0.6], STONE);
    }
    m
}
