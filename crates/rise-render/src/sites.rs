mod work;
pub use work::Worksite;

use crate::{IsoCamera, art::Sprite};
use rise_core::{
    Building, BuildingKind, EntityId, FactionId, ResearchProject, TICKS_PER_SECOND, World,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SiteLabels {
    #[default]
    Hidden,
    Inspect,
    Manage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vacancy {
    None,
    Open,
    Available,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelHit {
    Select(EntityId),
    Staff(EntityId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SiteLabel {
    pub id: EntityId,
    pub name: String,
    pub badge: Option<(Sprite, String)>,
    pub vacancy: Vacancy,
    pub anchor: (f32, f32),
    pub left: f32,
    pub top: f32,
    pub width: f32,
}

impl SiteLabels {
    pub fn layout(self, world: &World, viewer: FactionId, cam: &IsoCamera) -> Vec<SiteLabel> {
        if self == Self::Hidden || cam.map.expanded() {
            return Vec::new();
        }
        let staffing = self == Self::Manage && world.idle_citizens(viewer).next().is_some();
        let mut labels = Vec::new();
        for b in world
            .buildings
            .values()
            .filter(|b| b.owner == viewer && b.hp > 0)
        {
            let (x, y) = cam.world_to_screen(b.center());
            if !cam.contains(x, y, 0.)
                || (b.kind == BuildingKind::City && world.producer(viewer, b.id).is_none())
            {
                continue;
            }
            let mut label = SiteLabel::new(world, b);
            if staffing && label.vacancy == Vacancy::Open {
                label.vacancy = Vacancy::Available;
                label.width += SiteLabel::ACTION;
            }
            label.anchor = (x, y - Sprite::dimensions(b.kind).1 * cam.zoom * 0.43);
            if label.arrange(cam, &labels) {
                labels.push(label);
            }
        }
        labels
    }

    pub fn hit(
        self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        point: (f32, f32),
    ) -> Option<LabelHit> {
        self.layout(world, viewer, cam)
            .iter()
            .find_map(|label| label.hit(point))
    }
}

impl SiteLabel {
    pub const HEIGHT: f32 = 26.;
    pub const ACTION: f32 = 28.;

    fn new(world: &World, building: &Building) -> Self {
        let name = building.city_name.map_or_else(
            || {
                building
                    .wonder
                    .map_or(building.kind.spec().label, |w| w.spec().label)
                    .to_owned()
            },
            |name| {
                if world.is_capital(building.id) {
                    format!("★ {name}")
                } else {
                    name.to_string()
                }
            },
        );
        let (badge, vacancy) = status(world, building);
        let extra = badge
            .as_ref()
            .map_or(0., |(_, s)| 23. + 7. * s.chars().count() as f32);
        let width = (18. + name.chars().count() as f32 * 7.2 + extra).ceil();
        Self {
            id: building.id,
            name,
            badge,
            vacancy,
            anchor: (0., 0.),
            left: 0.,
            top: 0.,
            width,
        }
    }

    fn arrange(&mut self, cam: &IsoCamera, neighbors: &[Self]) -> bool {
        let (x, y) = self.anchor;
        let (mx, my, size) = cam.minimap_bounds();
        let max_left = cam.viewport_w - self.width - 4.;
        if max_left < 4. {
            return false;
        }
        let center = x - self.width * 0.5;
        for (dx, dy) in [
            (0., -1.),
            (0., 0.),
            (0., -2.),
            (0., 1.),
            (-0.75, -1.),
            (0.75, -1.),
            (0., -3.),
            (0., 2.),
        ] {
            self.left = (center + self.width * dx).clamp(4., max_left).round();
            self.top = (y + dy * (Self::HEIGHT + 5.)).round();
            if self.top < 4. || self.top + Self::HEIGHT + 4. > cam.viewport_h {
                continue;
            }
            if self.left < mx + size + 5. && self.top + Self::HEIGHT > my - 5. {
                continue;
            }
            if !neighbors.iter().any(|b| self.overlaps(b)) {
                return true;
            }
        }
        false
    }

    fn overlaps(&self, other: &Self) -> bool {
        (self.top - other.top).abs() < Self::HEIGHT + 3.
            && self.left < other.left + other.width + 4.
            && other.left < self.left + self.width + 4.
    }

    pub fn hit(&self, (x, y): (f32, f32)) -> Option<LabelHit> {
        if !(self.left..=self.left + self.width).contains(&x)
            || !(self.top..=self.top + Self::HEIGHT).contains(&y)
        {
            return None;
        }
        Some(
            if self.vacancy == Vacancy::Available && x >= self.left + self.width - Self::ACTION {
                LabelHit::Staff(self.id)
            } else {
                LabelHit::Select(self.id)
            },
        )
    }
}

fn status(world: &World, b: &Building) -> (Option<(Sprite, String)>, Vacancy) {
    if let Some(slots) = world.worker_slots(b.id)
        && let Some(resource) = b.kind.worker_resource()
    {
        let vacancy = if slots.available() > 0 {
            Vacancy::Open
        } else {
            Vacancy::None
        };
        return (
            Some((
                Sprite::resource(resource),
                format!("{}/{}", slots.assigned, slots.capacity),
            )),
            vacancy,
        );
    }
    let badge = if let Some(order) = b.queue.front() {
        let age = world.factions[&b.owner].age;
        Some((
            Sprite::unit(order.kind, age),
            seconds(u32::from(order.ticks_left)),
        ))
    } else if let Some((project, left)) = world.current_research(b.id) {
        let icon = match project {
            ResearchProject::AdvanceTo(age) => Sprite::age(age),
            ResearchProject::Technology(tech) => Sprite::research(tech),
            ResearchProject::Allegiance => {
                crate::art::Architecture::from(&world.factions[&b.owner]).building(b.kind)
            }
        };
        Some((icon, seconds(left)))
    } else {
        None
    };
    (badge, Vacancy::None)
}

fn seconds(ticks: u32) -> String {
    format!("{}s", ticks.div_ceil(TICKS_PER_SECOND))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::{Command, ManagementOrder, Staffing, TechTrack};

    const PLAYER: FactionId = FactionId(0);

    fn neighborhood() -> (World, IsoCamera, EntityId) {
        let world = World::new_skirmish(7, &["Local", "Other"]);
        let mut cam = IsoCamera::new(1200., 710.);
        cam.zoom = 2.15;
        let farm = world
            .buildings
            .values()
            .find(|b| b.owner == PLAYER && b.kind == BuildingKind::Farm)
            .unwrap();
        cam.focus_world(farm.center());
        let id = farm.id;
        (world, cam, id)
    }

    #[test]
    fn site_labels_only_expose_our_buildings_and_never_cover_other_labels_or_the_map() {
        let (mut world, mut cam, _) = neighborhood();
        world
            .vision
            .get_mut(&PLAYER)
            .unwrap()
            .reveal_circle(&world.map, 24, 24, 55);
        for (width, height, zoom) in [
            (1280., 660., 2.),
            (390., 442., 1.6),
            (320., 205., 0.5),
            (912., 430., 3.6),
        ] {
            cam.viewport_w = width;
            cam.viewport_h = height;
            cam.zoom = zoom;
            let (mx, my, size) = cam.minimap_bounds();
            let sites = SiteLabels::Manage.layout(&world, PLAYER, &cam);
            assert!(!sites.is_empty());
            for (index, site) in sites.iter().enumerate() {
                assert_eq!(world.buildings[&site.id].owner, PLAYER);
                assert!(site.top >= 0. && site.top + SiteLabel::HEIGHT <= height);
                assert!(site.left >= 0. && site.left + site.width <= width);
                assert!(site.left > mx + size || site.top + SiteLabel::HEIGHT < my);
                assert!(!sites[..index].iter().any(|other| other.overlaps(site)));
                let point = (site.left + 4., site.top + 7.);
                assert_eq!(
                    SiteLabels::Manage.hit(&world, PLAYER, &cam, point),
                    Some(LabelHit::Select(site.id))
                );
            }
        }
        cam.focus_tile(24, 24);
        let sites = SiteLabels::Manage.layout(&world, PLAYER, &cam);
        assert!(sites.iter().all(|s| world.buildings[&s.id].owner == PLAYER));
    }

    #[test]
    fn an_unstaffed_site_offers_one_job_only_in_live_management_mode() {
        let (mut world, cam, farm) = neighborhood();
        world.apply_command(
            PLAYER,
            &Command::Manage(ManagementOrder::Staff(Staffing::Release(farm))),
        );
        for (mode, vacancy, hit) in [
            (
                SiteLabels::Manage,
                Vacancy::Available,
                LabelHit::Staff(farm),
            ),
            (SiteLabels::Inspect, Vacancy::Open, LabelHit::Select(farm)),
        ] {
            let labels = mode.layout(&world, PLAYER, &cam);
            let farm = labels.iter().find(|s| s.id == farm).unwrap();
            assert_eq!(farm.vacancy, vacancy);
            assert_eq!(
                farm.hit((farm.left + farm.width - 8., farm.top + 3.)),
                Some(hit)
            );
        }
        world.apply_command(
            PLAYER,
            &Command::Manage(ManagementOrder::Staff(Staffing::Fill(farm))),
        );
        assert!(
            SiteLabels::Manage
                .layout(&world, PLAYER, &cam)
                .iter()
                .any(|s| s.id == farm && s.vacancy == Vacancy::None)
        );
    }

    #[test]
    fn the_active_library_shows_the_research_in_progress() {
        let (mut world, cam, _) = neighborhood();
        world.step(&[(PLAYER, Command::research(TechTrack::Science))]);
        let labels = SiteLabels::Manage.layout(&world, PLAYER, &cam);
        let site = labels
            .iter()
            .find(|s| world.buildings[&s.id].kind == BuildingKind::Library)
            .unwrap();
        let Some((icon, time)) = &site.badge else {
            unreachable!()
        };
        assert_eq!(*icon, Sprite::research(TechTrack::Science));
        assert!(time.ends_with('s'));
        assert!(SiteLabels::Hidden.layout(&world, PLAYER, &cam).is_empty());
    }
}
