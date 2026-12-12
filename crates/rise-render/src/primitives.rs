mod settlement;

use std::collections::BTreeMap;

use rise_core::{BuildingKind, ResourceKind, UnitKind};

use crate::mesh::{Mesh, MeshError, Rgb, SurfacePaint, Vec3, load_glb};

const STONE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(204, 195, 174));
const STONE_DARK: SurfacePaint = SurfacePaint::Fixed(Rgb::new(119, 124, 119));
const WOOD: SurfacePaint = SurfacePaint::Fixed(Rgb::new(151, 101, 57));
const ROOF_GOLD: SurfacePaint = SurfacePaint::Fixed(Rgb::new(218, 164, 74));
const FOLIAGE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(49, 119, 65));
const WHEAT: SurfacePaint = SurfacePaint::Fixed(Rgb::new(224, 190, 74));
const ORE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(132, 148, 168));
const SKIN: SurfacePaint = SurfacePaint::Fixed(Rgb::new(226, 184, 152));
const TEAM: SurfacePaint = SurfacePaint::TeamColor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MeshKey {
    Building(BuildingKind),
    Unit(UnitKind),
    Resource(ResourceKind),
    TradePost,
}

#[derive(Clone, Debug)]
pub struct MeshLibrary {
    meshes: BTreeMap<MeshKey, Mesh>,
}

impl Default for MeshLibrary {
    fn default() -> Self {
        use MeshKey::{Building, Resource, Unit};

        let meshes = [
            Building(BuildingKind::City),
            Building(BuildingKind::Farm),
            Building(BuildingKind::Woodcutter),
            Building(BuildingKind::Mine),
            Building(BuildingKind::Barracks),
            Building(BuildingKind::Library),
            Building(BuildingKind::Wonder),
            Building(BuildingKind::Market),
            Building(BuildingKind::Watchtower),
            Building(BuildingKind::Stable),
            Building(BuildingKind::SiegeFactory),
            Unit(UnitKind::Citizen),
            Unit(UnitKind::Hoplite),
            Unit(UnitKind::Slinger),
            Unit(UnitKind::Cavalry),
            Unit(UnitKind::Siege),
            Unit(UnitKind::SupplyWagon),
            Unit(UnitKind::Scout),
            Unit(UnitKind::Caravan),
            Unit(UnitKind::Merchant),
            MeshKey::TradePost,
            Resource(ResourceKind::Food),
            Resource(ResourceKind::Timber),
            Resource(ResourceKind::Metal),
            Resource(ResourceKind::Wealth),
            Resource(ResourceKind::Knowledge),
            Resource(ResourceKind::Oil),
        ]
        .into_iter()
        .map(|key| (key, procedural_mesh(key)))
        .collect();
        Self { meshes }
    }
}

impl MeshLibrary {
    pub fn get(&self, key: MeshKey) -> Option<&Mesh> {
        self.meshes.get(&key)
    }

    pub fn override_from_glb(&mut self, key: MeshKey, bytes: &[u8]) -> Result<(), MeshError> {
        let mesh = load_glb(bytes)?;
        self.meshes.insert(key, mesh);
        Ok(())
    }
}

fn cube(m: &mut Mesh, half_x: f32, y0: f32, y1: f32, half_z: f32, paint: SurfacePaint) {
    m.add_box(
        Vec3::new(-half_x, y0, -half_z),
        Vec3::new(half_x, y1, half_z),
        paint,
    );
}

fn building_mesh(kind: BuildingKind) -> Mesh {
    type Wall = (f32, f32, f32, f32, SurfacePaint);
    type Roof = (f32, f32, f32, SurfacePaint);
    let (walls, roofs): (&[Wall], &[Roof]) = match kind {
        BuildingKind::City => return settlement::city(),
        BuildingKind::Barracks => return settlement::barracks(),
        BuildingKind::Farm => return settlement::farm(),
        BuildingKind::Woodcutter => return settlement::woodcutter(),
        BuildingKind::Watchtower => return settlement::watchtower(),
        BuildingKind::Stable => return settlement::stable(),
        BuildingKind::SiegeFactory => return settlement::siege_factory(),
        BuildingKind::Mine => (
            &[(0.56, 0.0, 0.55, 0.48, ORE), (0.22, 0.55, 0.82, 0.2, TEAM)],
            &[],
        ),
        BuildingKind::Library => return settlement::library(),
        BuildingKind::Wonder => (
            &[(0.78, 0.0, 0.18, 0.72, STONE)],
            &[(0.18, 0.76, 1.55, ROOF_GOLD), (1.5, 0.24, 0.34, TEAM)],
        ),
        BuildingKind::Market => (
            &[
                (0.62, 0.0, 0.16, 0.52, STONE),
                (0.48, 0.16, 0.5, 0.34, WOOD),
            ],
            &[(0.5, 0.52, 0.32, TEAM)],
        ),
    };
    let mut mesh = Mesh::default();
    for &(half_x, bottom, top, half_z, paint) in walls {
        cube(&mut mesh, half_x, bottom, top, half_z, paint);
    }
    for &(base, half_width, height, paint) in roofs {
        mesh.add_pyramid(Vec3::new(0.0, base, 0.0), half_width, height, paint);
    }
    mesh
}

fn person(
    mesh: &mut Mesh,
    torso_half: f32,
    torso_height: f32,
    head_half: f32,
    head_top: f32,
    head_paint: SurfacePaint,
) {
    cube(mesh, torso_half, 0.0, torso_height, torso_half, TEAM);
    cube(
        mesh,
        head_half,
        torso_height,
        head_top,
        head_half,
        head_paint,
    );
}
fn dressed_person(mesh: &mut Mesh, width: f32, height: f32, helmet: bool) {
    let cloth = SurfacePaint::Fixed(Rgb::new(211, 199, 170));
    let leather = SurfacePaint::Fixed(Rgb::new(105, 69, 43));
    for x in [-width * 0.55, width * 0.55] {
        mesh.add_box(
            Vec3::new(x - width * 0.38, 0.0, -width * 0.55),
            Vec3::new(x + width * 0.38, height * 0.34, width * 0.55),
            leather,
        );
    }
    cube(mesh, width, height * 0.3, height, width * 0.7, cloth);
    cube(
        mesh,
        width * 1.05,
        height * 0.62,
        height * 0.78,
        width * 0.75,
        TEAM,
    );
    for x in [-width * 1.1, width * 1.1] {
        mesh.add_box(
            Vec3::new(x - width * 0.23, height * 0.38, -width * 0.45),
            Vec3::new(x + width * 0.23, height * 0.85, width * 0.45),
            SKIN,
        );
    }
    cube(
        mesh,
        width * 0.68,
        height,
        height + 0.17,
        width * 0.68,
        SKIN,
    );
    if helmet {
        cube(
            mesh,
            width * 0.78,
            height + 0.12,
            height + 0.19,
            width * 0.78,
            STONE_DARK,
        );
    }
}

fn procedural_mesh(key: MeshKey) -> Mesh {
    let mut m = Mesh::default();
    match key {
        MeshKey::Building(kind) => return building_mesh(kind),
        MeshKey::Unit(UnitKind::Citizen) => return citizen(),
        MeshKey::Unit(UnitKind::Hoplite) => {
            dressed_person(&mut m, 0.16, 0.48, true);
            add_gear(
                &mut m,
                &[
                    ([0.17, 0.12, -0.15], [0.24, 0.43, 0.15], ROOF_GOLD),
                    ([-0.23, 0.05, -0.025], [-0.19, 0.84, 0.025], WOOD),
                ],
            );
            m.add_pyramid(Vec3::new(-0.21, 0.84, 0.0), 0.04, 0.1, STONE);
            cube(&mut m, 0.04, 0.67, 0.74, 0.13, ROOF_GOLD);
        }
        MeshKey::Unit(UnitKind::Slinger) => {
            dressed_person(&mut m, 0.13, 0.45, false);
            add_gear(
                &mut m,
                &[
                    ([0.13, 0.17, -0.12], [0.22, 0.31, 0.04], WOOD),
                    ([-0.23, 0.35, -0.02], [-0.17, 0.59, 0.02], WOOD),
                ],
            );
        }
        MeshKey::Unit(UnitKind::Cavalry) => return cavalry(),
        MeshKey::Unit(UnitKind::Siege) => {
            cube(&mut m, 0.34, 0.0, 0.26, 0.24, WOOD);
            cube(&mut m, 0.14, 0.26, 0.62, 0.14, STONE_DARK);
            m.add_pyramid(Vec3::new(0.0, 0.62, 0.0), 0.16, 0.24, TEAM);
        }
        MeshKey::Unit(UnitKind::SupplyWagon) => {
            cube(&mut m, 0.3, 0.0, 0.22, 0.2, WOOD);
            cube(&mut m, 0.26, 0.22, 0.56, 0.18, STONE);
            m.add_pyramid(Vec3::new(0.0, 0.56, 0.0), 0.26, 0.16, TEAM);
        }
        MeshKey::Unit(UnitKind::Scout) => return scout(),
        MeshKey::Unit(UnitKind::Caravan) => {
            cube(&mut m, 0.31, 0.0, 0.22, 0.17, WOOD);
            cube(&mut m, 0.19, 0.22, 0.43, 0.15, WHEAT);
            m.add_pyramid(Vec3::new(0.0, 0.43, 0.0), 0.21, 0.16, TEAM);
        }
        MeshKey::Unit(UnitKind::Merchant) => {
            person(&mut m, 0.11, 0.45, 0.1, 0.61, SKIN);
            cube(&mut m, 0.17, 0.12, 0.36, 0.19, WHEAT);
        }
        MeshKey::TradePost => {
            cube(&mut m, 0.29, 0.0, 0.29, 0.29, WOOD);
            m.add_pyramid(Vec3::new(0.0, 0.29, 0.0), 0.34, 0.29, TEAM);
        }
        MeshKey::Resource(kind) => return resource_mesh(kind),
    }
    m
}

fn citizen() -> Mesh {
    equipped_villager(
        0.14,
        &[
            ([0.17, 0.06, -0.03], [0.21, 0.57, 0.03], WOOD),
            ([0.13, 0.49, -0.1], [0.25, 0.55, 0.1], STONE_DARK),
        ],
    )
}

fn scout() -> Mesh {
    let mut m = equipped_villager(
        0.12,
        &[
            ([-0.15, 0.22, -0.16], [0.15, 0.41, -0.09], WOOD),
            ([0.14, 0.04, -0.03], [0.18, 0.72, 0.03], WOOD),
        ],
    );
    m.add_pyramid(Vec3::new(0.16, 0.72, 0.0), 0.04, 0.09, STONE);
    m
}

fn equipped_villager(width: f32, parts: &[Gear]) -> Mesh {
    let mut m = Mesh::default();
    dressed_person(&mut m, width, 0.42, false);
    add_gear(&mut m, parts);
    m
}

type Gear = ([f32; 3], [f32; 3], SurfacePaint);

fn add_gear(mesh: &mut Mesh, parts: &[Gear]) {
    for &([x0, y0, z0], [x1, y1, z1], paint) in parts {
        mesh.add_box(Vec3::new(x0, y0, z0), Vec3::new(x1, y1, z1), paint);
    }
}

fn cavalry() -> Mesh {
    let mut m = Mesh::default();
    let hide = SurfacePaint::Fixed(Rgb::new(123, 76, 45));
    for x in [-0.2, 0.2] {
        for z in [-0.11, 0.11] {
            m.add_box(
                Vec3::new(x - 0.05, 0.0, z - 0.04),
                Vec3::new(x + 0.05, 0.24, z + 0.04),
                hide,
            );
        }
    }
    cube(&mut m, 0.28, 0.2, 0.43, 0.16, hide);
    add_gear(
        &mut m,
        &[
            ([0.2, 0.34, -0.1], [0.34, 0.59, 0.1], hide),
            ([0.28, 0.47, -0.09], [0.42, 0.59, 0.09], hide),
            ([-0.34, 0.18, -0.04], [-0.27, 0.38, 0.04], STONE_DARK),
        ],
    );
    cube(&mut m, 0.14, 0.41, 0.46, 0.17, TEAM);
    cube(&mut m, 0.11, 0.46, 0.7, 0.1, STONE);
    cube(&mut m, 0.08, 0.7, 0.83, 0.08, SKIN);
    cube(&mut m, 0.09, 0.8, 0.86, 0.09, STONE_DARK);
    add_gear(&mut m, &[([-0.18, 0.45, -0.02], [-0.14, 0.93, 0.02], WOOD)]);
    m
}

fn resource_mesh(kind: ResourceKind) -> Mesh {
    let mut m = Mesh::default();
    match kind {
        ResourceKind::Timber => {
            cube(&mut m, 0.09, 0.0, 0.45, 0.09, WOOD);
            for (x, z, y, size) in [
                (-0.17, 0.0, 0.34, 0.25),
                (0.17, 0.05, 0.38, 0.25),
                (0.0, -0.13, 0.5, 0.26),
            ] {
                m.add_pyramid(Vec3::new(x, y, z), size, 0.43, FOLIAGE);
            }
        }
        ResourceKind::Metal | ResourceKind::Oil => {
            for (x, z, size, height, paint) in [
                (-0.2, -0.1, 0.24, 0.3, STONE_DARK),
                (0.12, 0.08, 0.3, 0.43, ORE),
                (0.25, -0.18, 0.17, 0.24, STONE),
            ] {
                m.add_pyramid(Vec3::new(x, 0.0, z), size, height, paint);
            }
        }
        ResourceKind::Food | ResourceKind::Wealth | ResourceKind::Knowledge => {
            cube(&mut m, 0.34, 0.0, 0.1, 0.27, WOOD);
            for (x, z) in [
                (-0.2, -0.12),
                (0.0, -0.12),
                (0.2, -0.12),
                (-0.2, 0.12),
                (0.0, 0.12),
                (0.2, 0.12),
            ] {
                m.add_box(
                    Vec3::new(x - 0.07, 0.1, z - 0.07),
                    Vec3::new(x + 0.07, 0.28, z + 0.07),
                    WHEAT,
                );
                m.add_pyramid(Vec3::new(x, 0.28, z), 0.08, 0.12, ROOF_GOLD);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_library_provides_meshes_for_every_entity_kind() {
        let lib = MeshLibrary::default();
        assert!(lib.get(MeshKey::Building(BuildingKind::City)).is_some());
        assert!(
            lib.get(MeshKey::Building(BuildingKind::Watchtower))
                .is_some()
        );
        assert!(lib.get(MeshKey::Building(BuildingKind::Stable)).is_some());
        assert!(
            lib.get(MeshKey::Building(BuildingKind::SiegeFactory))
                .is_some()
        );
        assert!(lib.get(MeshKey::Unit(UnitKind::Cavalry)).is_some());
        assert!(lib.get(MeshKey::Unit(UnitKind::Scout)).is_some());
        assert!(lib.get(MeshKey::Resource(ResourceKind::Timber)).is_some());
    }

    #[test]
    fn landmark_meshes_are_deterministic_and_have_distinct_heights() {
        let city = building_mesh(BuildingKind::City);
        assert_eq!(city, building_mesh(BuildingKind::City));
        let city_top = city
            .triangles
            .iter()
            .flat_map(|triangle| triangle.verts)
            .map(|vertex| vertex.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let library_top = building_mesh(BuildingKind::Library)
            .triangles
            .iter()
            .flat_map(|triangle| triangle.verts)
            .map(|vertex| vertex.y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(city_top > library_top);
    }
}
