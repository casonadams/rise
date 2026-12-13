use super::{BattleView, Trail};
use crate::IsoCamera;
use rise_core::{
    FactionId, ResourceKind, Terrain, Tick, Vec2, Visibility, World,
    sim::{Impact, Labor},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImpactSound {
    pub time: Tick,
    pub pan: i8,
    pub impact: Impact,
    pub trail: Trail,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Soundscape {
    pub water: u8,
    pub forest: u8,
    pub work: Option<i8>,
    pub impact: Option<ImpactSound>,
}

impl BattleView {
    pub fn soundscape(&self, world: &World, viewer: FactionId, camera: &IsoCamera) -> Soundscape {
        if camera.map.expanded() || camera.viewport_w <= 0. || camera.viewport_h <= 0. {
            return Soundscape::default();
        }
        let (water, forest) = terrain(world, viewer, camera);
        let work = self
            .movement
            .values()
            .filter(|track| {
                matches!(
                    track.labor,
                    Some(
                        Labor::Build
                            | Labor::Repair
                            | Labor::Harvest(ResourceKind::Timber | ResourceKind::Metal)
                    )
                )
            })
            .filter_map(|track| pan(camera, track.to))
            .min_by_key(|p| p.abs());
        let impact = self
            .effects()
            .iter()
            .filter_map(|hit| {
                let time = Tick(hit.launched.0 + hit.travel_ticks);
                let elapsed = world.tick.0.checked_sub(time.0)?;
                if elapsed >= u64::from(rise_core::TICKS_PER_SECOND) / 3 {
                    return None;
                }
                let pan = pan(camera, hit.target.pos)?;
                Some(ImpactSound {
                    time,
                    pan,
                    impact: hit.impact,
                    trail: hit.trail,
                })
            })
            .max_by_key(|hit| {
                (
                    hit.time,
                    hit.impact != Impact::Hit,
                    hit.trail == Trail::Heavy,
                    -hit.pan.abs(),
                )
            });
        Soundscape {
            water,
            forest,
            work,
            impact,
        }
    }
}

fn pan(camera: &IsoCamera, position: Vec2) -> Option<i8> {
    let (x, y) = camera.world_to_screen(position);
    camera
        .contains(x, y, 0.)
        .then(|| ((x / camera.viewport_w - 0.5) * 160.).round() as i8)
}

fn terrain(world: &World, viewer: FactionId, camera: &IsoCamera) -> (u8, u8) {
    const COLUMNS: u8 = 9;
    const ROWS: u8 = 5;
    let sample = |n: u8, total: u8| (f32::from(n) + 0.5) / f32::from(total);
    let mut water = 0;
    let mut forest = 0;
    for i in 0..COLUMNS {
        for j in 0..ROWS {
            let (x, y) = camera
                .screen_to_world(
                    sample(i, COLUMNS) * camera.viewport_w,
                    sample(j, ROWS) * camera.viewport_h,
                )
                .to_tile();
            if world.map.in_bounds(x, y)
                && world.visibility_at(viewer, x, y) == Visibility::Unexplored
            {
                continue;
            }
            match world.map.terrain_at(x, y) {
                Terrain::Water | Terrain::Bridge => water += 1,
                Terrain::Forest => forest += 1,
                Terrain::Grass | Terrain::Hill => {}
            }
        }
    }
    let share = |n: u16| (n * 100 / u16::from(COLUMNS * ROWS)) as u8;
    (share(water), share(forest))
}
