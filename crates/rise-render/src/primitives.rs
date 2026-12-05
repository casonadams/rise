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
        let mut meshes = BTreeMap::new();
        for kind in [
            BuildingKind::City,
            BuildingKind::Farm,
            BuildingKind::Woodcutter,
            BuildingKind::Mine,
            BuildingKind::Barracks,
            BuildingKind::Library,
            BuildingKind::Wonder,
        ] {
            meshes.insert(MeshKey::Building(kind), building_mesh(kind));
        }
        for kind in [
            UnitKind::Citizen,
            UnitKind::Hoplite,
            UnitKind::Slinger,
            UnitKind::Cavalry,
            UnitKind::Siege,
            UnitKind::SupplyWagon,
        ] {
            meshes.insert(MeshKey::Unit(kind), unit_mesh(kind));
        }
        for kind in [
            ResourceKind::Food,
            ResourceKind::Timber,
            ResourceKind::Metal,
            ResourceKind::Wealth,
            ResourceKind::Knowledge,
            ResourceKind::Oil,
        ] {
            meshes.insert(MeshKey::Resource(kind), resource_mesh(kind));
        }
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
    let mut m = Mesh::default();
    match kind {
        BuildingKind::City => {
            cube(&mut m, 0.65, 0.0, 0.75, 0.65, STONE);
            cube(&mut m, 0.35, 0.75, 1.35, 0.35, STONE_DARK);
            m.add_pyramid(Vec3::new(0.0, 1.35, 0.0), 0.42, 0.45, TEAM);
        }
        BuildingKind::Barracks => {
            cube(&mut m, 0.52, 0.0, 0.65, 0.45, STONE_DARK);
            m.add_pyramid(Vec3::new(0.0, 0.65, 0.0), 0.56, 0.35, TEAM);
        }
        BuildingKind::Farm => {
            cube(&mut m, 0.55, 0.0, 0.12, 0.55, WHEAT);
            cube(&mut m, 0.22, 0.12, 0.55, 0.22, WOOD);
            m.add_pyramid(Vec3::new(0.0, 0.55, 0.0), 0.28, 0.28, TEAM);
        }
        BuildingKind::Woodcutter => {
            cube(&mut m, 0.42, 0.0, 0.48, 0.42, WOOD);
            m.add_pyramid(Vec3::new(0.0, 0.48, 0.0), 0.46, 0.28, TEAM);
        }
        BuildingKind::Mine => {
            cube(&mut m, 0.48, 0.0, 0.52, 0.42, ORE);
            cube(&mut m, 0.2, 0.52, 0.78, 0.2, TEAM);
        }
        BuildingKind::Library => {
            cube(&mut m, 0.5, 0.0, 0.6, 0.5, STONE);
            m.add_pyramid(Vec3::new(0.0, 0.6, 0.0), 0.54, 0.4, ROOF_GOLD);
        }
        BuildingKind::Wonder => {
            cube(&mut m, 0.72, 0.0, 0.16, 0.72, STONE);
            m.add_pyramid(Vec3::new(0.0, 0.16, 0.0), 0.68, 1.45, ROOF_GOLD);
            m.add_pyramid(Vec3::new(0.0, 1.4, 0.0), 0.2, 0.3, TEAM);
        }
    }
    m
}

fn unit_mesh(kind: UnitKind) -> Mesh {
    let mut m = Mesh::default();
    match kind {
        UnitKind::Citizen => {
            cube(&mut m, 0.14, 0.0, 0.42, 0.14, TEAM);
            cube(&mut m, 0.1, 0.42, 0.62, 0.1, SKIN);
        }
        UnitKind::Hoplite => {
            cube(&mut m, 0.16, 0.0, 0.48, 0.16, TEAM);
            cube(&mut m, 0.11, 0.48, 0.68, 0.11, STONE);
            m.add_box(
                Vec3::new(0.16, 0.12, -0.06),
                Vec3::new(0.24, 0.52, 0.14),
                ROOF_GOLD,
            );
        }
        UnitKind::Slinger => {
            cube(&mut m, 0.13, 0.0, 0.45, 0.13, TEAM);
            m.add_pyramid(Vec3::new(0.0, 0.45, 0.0), 0.14, 0.22, WOOD);
        }
        UnitKind::Cavalry => {
            cube(&mut m, 0.28, 0.0, 0.36, 0.16, WOOD);
            cube(&mut m, 0.12, 0.36, 0.72, 0.12, TEAM);
            cube(&mut m, 0.09, 0.72, 0.9, 0.09, STONE);
        }
        UnitKind::Siege => {
            cube(&mut m, 0.34, 0.0, 0.26, 0.24, WOOD);
            cube(&mut m, 0.14, 0.26, 0.62, 0.14, STONE_DARK);
            m.add_pyramid(Vec3::new(0.0, 0.62, 0.0), 0.16, 0.24, TEAM);
        }
        UnitKind::SupplyWagon => {
            cube(&mut m, 0.3, 0.0, 0.22, 0.2, WOOD);
            cube(&mut m, 0.26, 0.22, 0.56, 0.18, STONE);
            m.add_pyramid(Vec3::new(0.0, 0.56, 0.0), 0.26, 0.16, TEAM);
        }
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
        assert!(lib.get(MeshKey::Resource(ResourceKind::Timber)).is_some());
    }
}
