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
