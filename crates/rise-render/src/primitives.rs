mod settlement;

use std::collections::BTreeMap;

use rise_core::{BuildingKind, ResourceKind, UnitKind};

use crate::mesh::{Mesh, MeshError, Rgb, SurfacePaint, Vec3, load_glb};

const STONE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(196, 188, 174));
const STONE_DARK: SurfacePaint = SurfacePaint::Fixed(Rgb::new(136, 130, 120));
const WOOD: SurfacePaint = SurfacePaint::Fixed(Rgb::new(150, 104, 62));
const ROOF_GOLD: SurfacePaint = SurfacePaint::Fixed(Rgb::new(212, 162, 76));
const FOLIAGE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(46, 114, 58));
const WHEAT: SurfacePaint = SurfacePaint::Fixed(Rgb::new(224, 190, 74));
const ORE: SurfacePaint = SurfacePaint::Fixed(Rgb::new(132, 148, 168));
const SKIN: SurfacePaint = SurfacePaint::Fixed(Rgb::new(226, 184, 152));
const TEAM: SurfacePaint = SurfacePaint::TeamColor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MeshKey {
    Building(BuildingKind),
    Unit(UnitKind),
    Resource(ResourceKind),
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
            Unit(UnitKind::Citizen),
            Unit(UnitKind::Hoplite),
            Unit(UnitKind::Slinger),
            Unit(UnitKind::Cavalry),
            Unit(UnitKind::Siege),
            Unit(UnitKind::SupplyWagon),
            Unit(UnitKind::Scout),
            Unit(UnitKind::Caravan),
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
        BuildingKind::Barracks => (
            &[(0.52, 0.0, 0.65, 0.45, STONE_DARK)],
            &[(0.65, 0.56, 0.35, TEAM)],
        ),
        BuildingKind::Farm => return settlement::farm(),
        BuildingKind::Woodcutter => (
            &[(0.42, 0.0, 0.48, 0.42, WOOD)],
            &[(0.48, 0.46, 0.28, TEAM)],
        ),
        BuildingKind::Mine => (
            &[(0.48, 0.0, 0.52, 0.42, ORE), (0.2, 0.52, 0.78, 0.2, TEAM)],
            &[],
        ),
        BuildingKind::Library => return settlement::library(),
        BuildingKind::Wonder => (
            &[(0.72, 0.0, 0.16, 0.72, STONE)],
            &[(0.16, 0.68, 1.45, ROOF_GOLD), (1.4, 0.2, 0.3, TEAM)],
        ),
        BuildingKind::Market => (
            &[
                (0.58, 0.0, 0.15, 0.48, STONE),
                (0.45, 0.15, 0.44, 0.32, WOOD),
            ],
            &[(0.44, 0.5, 0.28, TEAM)],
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

fn procedural_mesh(key: MeshKey) -> Mesh {
    let mut m = Mesh::default();
    match key {
        MeshKey::Building(kind) => return building_mesh(kind),
        MeshKey::Unit(UnitKind::Citizen) => {
            cube(&mut m, 0.14, 0.0, 0.42, 0.14, TEAM);
            cube(&mut m, 0.1, 0.42, 0.62, 0.1, SKIN);
        }
        MeshKey::Unit(UnitKind::Hoplite) => {
            cube(&mut m, 0.16, 0.0, 0.48, 0.16, TEAM);
            cube(&mut m, 0.11, 0.48, 0.68, 0.11, STONE);
            m.add_box(
                Vec3::new(0.16, 0.12, -0.06),
                Vec3::new(0.24, 0.52, 0.14),
                ROOF_GOLD,
            );
        }
        MeshKey::Unit(UnitKind::Slinger) => {
            cube(&mut m, 0.13, 0.0, 0.45, 0.13, TEAM);
            m.add_pyramid(Vec3::new(0.0, 0.45, 0.0), 0.14, 0.22, WOOD);
        }
        MeshKey::Unit(UnitKind::Cavalry) => {
            cube(&mut m, 0.28, 0.0, 0.36, 0.16, WOOD);
            cube(&mut m, 0.12, 0.36, 0.72, 0.12, TEAM);
            cube(&mut m, 0.09, 0.72, 0.9, 0.09, STONE);
        }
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
        MeshKey::Unit(UnitKind::Scout) => {
            cube(&mut m, 0.12, 0.0, 0.42, 0.12, TEAM);
            cube(&mut m, 0.09, 0.42, 0.61, 0.09, SKIN);
            m.add_box(
                Vec3::new(0.12, 0.0, -0.04),
                Vec3::new(0.17, 0.73, 0.02),
                WOOD,
            );
        }
        MeshKey::Unit(UnitKind::Caravan) => {
            cube(&mut m, 0.31, 0.0, 0.22, 0.17, WOOD);
            cube(&mut m, 0.19, 0.22, 0.43, 0.15, WHEAT);
            m.add_pyramid(Vec3::new(0.0, 0.43, 0.0), 0.21, 0.16, TEAM);
        }
        MeshKey::Resource(kind) => return resource_mesh(kind),
    }
    m
}

fn resource_mesh(kind: ResourceKind) -> Mesh {
    let mut m = Mesh::default();
    match kind {
        ResourceKind::Timber => {
            cube(&mut m, 0.08, 0.0, 0.3, 0.08, WOOD);
            m.add_pyramid(Vec3::new(0.0, 0.28, 0.0), 0.32, 0.62, FOLIAGE);
        }
        ResourceKind::Metal | ResourceKind::Oil => {
            m.add_pyramid(Vec3::new(0.0, 0.0, 0.0), 0.36, 0.42, ORE);
        }
        ResourceKind::Food | ResourceKind::Wealth | ResourceKind::Knowledge => {
            cube(&mut m, 0.34, 0.0, 0.2, 0.34, WHEAT);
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
