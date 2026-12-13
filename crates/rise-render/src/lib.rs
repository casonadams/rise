pub mod art;
mod atlas;
pub use atlas::{OpeningPin, opening_svg};
pub mod aviation;
pub mod battle;
pub mod camera;
#[cfg(target_arch = "wasm32")]
pub mod canvas2d;
mod colors;
pub mod crown;
pub mod history;
pub mod manifest;
pub mod mesh;
pub mod orders;
pub mod overview;
mod picking;
mod plots;
pub use plots::{next_site, suggested_sites, suggests_sites_for};
pub mod presentation;
pub mod primitives;
pub use picking::UnitHit;
pub mod scene;
pub mod sites;
#[cfg(any(target_arch = "wasm32", test))]
mod terrain;

pub use camera::{IsoCamera, MapMode};
pub use manifest::AssetManifest;
pub use mesh::{Mesh, MeshError, Rgb, SurfacePaint, Triangle, Vec3, load_glb};
pub use primitives::{MeshKey, MeshLibrary};
pub use scene::{
    FrameScene, Placement, PlacementGhost, RenderOverlay, SelectRect, faction_color, faction_rgb,
    resource_color, terrain_color,
};
