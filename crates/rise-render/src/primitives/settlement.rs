use super::{Mesh, ROOF_GOLD, Rgb, STONE, STONE_DARK, SurfacePaint, TEAM, Vec3, WHEAT, WOOD, cube};
use crate::mesh::horizontal_corners;

const TILE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(187, 85, 52));

pub(super) fn city() -> Mesh {
    let mut m = Mesh::default();
    cube(&mut m, 1.02, 0.0, 0.12, 0.82, STONE_DARK);
    cube(&mut m, 0.77, 0.12, 0.83, 0.58, STONE);
    tiled_gable(&mut m, Vec3::new(0.0, 0.83, 0.0), 0.85, 0.66, 0.49);
    for (x, z, h) in [(-0.7, 0.44, 1.02), (0.66, -0.4, 1.46)] {
        block(
            &mut m,
            [x - 0.23, x + 0.23],
            [0.1, h],
            [z - 0.23, z + 0.23],
            STONE,
        );
        m.add_pyramid(Vec3::new(x, h, z), 0.3, 0.44, TEAM);
    }
    block(&mut m, [-0.16, 0.16], [0.12, 0.66], [0.58, 0.6], WOOD);
    block(&mut m, [-0.12, 0.12], [0.87, 1.16], [0.59, 0.62], TEAM);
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
}
