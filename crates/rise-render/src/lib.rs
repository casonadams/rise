pub mod camera;
#[cfg(target_arch = "wasm32")]
pub mod canvas2d;
pub mod manifest;
pub mod mesh;
pub mod primitives;
pub mod scene;

pub use camera::IsoCamera;
pub use manifest::AssetManifest;
pub use mesh::{Mesh, MeshError, Rgb, SurfacePaint, Triangle, Vec3, load_glb};
pub use primitives::{MeshKey, MeshLibrary};
pub use scene::{
    FrameScene, PlacementGhost, RenderOverlay, SelectRect, faction_color, faction_rgb,
    resource_color, terrain_color,
};
