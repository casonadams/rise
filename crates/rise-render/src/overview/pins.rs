use crate::{IsoCamera, MapMode, art::Sprite};
use rise_core::{
    FIXED_SCALE, FactionId, RareKind, ResourceKind, Vec2, World,
    sim::{Landmark, LandmarkStatus},
    vision::KnownDeposit,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Deposit(KnownDeposit),
    Oil,
    Rare(RareKind),
    Shoal,
    Landmark(Landmark, LandmarkStatus),
}

impl Feature {
    pub const DEPOSIT: &str = "#8cd1ea";
    pub const OIL: &str = "#f4f3ef";
    pub const RARE: &str = "#ffd789";
    pub const SHOAL: &str = "#8ce9d5";
    pub const CACHE: &str = "#ffcb64";
    pub const SURVEYED: &str = "#97cbb9";

    pub const fn landmark_tint(status: LandmarkStatus) -> &'static str {
        match status {
            LandmarkStatus::Lost => Self::CACHE,
            LandmarkStatus::Surveyed | LandmarkStatus::Restored { .. } => Self::SURVEYED,
        }
    }

    pub fn symbol(self) -> (Sprite, &'static str) {
        match self {
            Self::Deposit(node) => (Sprite::resource(node.kind), Self::DEPOSIT),
            Self::Oil => (Sprite::resource(ResourceKind::Oil), Self::OIL),
            Self::Rare(kind) => (Sprite::rare(kind), Self::RARE),
            Self::Shoal => (Sprite::wildlife(2), Self::SHOAL),
            Self::Landmark(site, state) => {
                (Sprite::treasure(site.kind), Self::landmark_tint(state))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourcePin {
    pub pos: Vec2,
    pub feature: Feature,
}

impl ResourcePin {
    pub fn known(world: &World, viewer: FactionId) -> impl Iterator<Item = Self> + '_ {
        let deposits = world.known_deposits(viewer).map(|node| Self {
            pos: node.pos,
            feature: Feature::Deposit(node),
        });
        let oil = world.discovered_oil(viewer).map(|(x, y)| Self {
            pos: Vec2::from_tile(x, y),
            feature: Feature::Oil,
        });
        let goods = world.discovered_rares(viewer).map(|site| Self {
            pos: site.pos,
            feature: Feature::Rare(site.kind),
        });
        let shoals = world.discovered_shoals(viewer).map(|pos| Self {
            pos,
            feature: Feature::Shoal,
        });
        let sites = world.known_landmarks(viewer).map(|(site, state)| Self {
            pos: site.pos,
            feature: Feature::Landmark(site, state),
        });
        deposits.chain(oil).chain(goods).chain(shoals).chain(sites)
    }

    pub fn size(tile_width: f32) -> f32 {
        (tile_width * 1.6).clamp(10., 23.)
    }

    pub fn outer_radius(self, tile_width: f32) -> f32 {
        let pad = if matches!(self.feature, Feature::Landmark(..)) {
            3.
        } else {
            0.
        };
        Self::radius(tile_width) + pad
    }

    pub fn radius(tile_width: f32) -> f32 {
        Self::size(tile_width) * 0.58
    }
}

pub(crate) fn chart_point(pos: Vec2, step: (f64, f64)) -> (f64, f64) {
    (
        step.0 * f64::from(pos.x) / f64::from(FIXED_SCALE),
        step.1 * f64::from(pos.y) / f64::from(FIXED_SCALE),
    )
}

impl IsoCamera {
    pub fn resource_pin(
        &self,
        world: &World,
        viewer: FactionId,
        at: (f32, f32),
    ) -> Option<ResourcePin> {
        if self.map != MapMode::Resources {
            return None;
        }
        self.minimap_hit_test(at.0, at.1, world.map.width, world.map.height)?;
        let (x, y, side) = self.minimap_bounds();
        let step = (
            f64::from(side) / f64::from(world.map.width),
            f64::from(side) / f64::from(world.map.height),
        );

        let distance = |pin: &ResourcePin| {
            let (u, v) = chart_point(pin.pos, step);
            let dx = f64::from(at.0 - x) - u;
            let dy = f64::from(at.1 - y) - v;
            dx * dx + dy * dy
        };
        ResourcePin::known(world, viewer)
            .filter(|pin| distance(pin) <= f64::from(pin.outer_radius(step.0 as f32)).powi(2))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }
}
