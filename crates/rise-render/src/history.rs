mod chart;
mod territory;

use rise_core::{Age, FactionId, TICKS_PER_SECOND, Tick, World};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use territory::Territory;

const INTERVAL: u64 = 10 * TICKS_PER_SECOND as u64;
const SEGMENTS: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    samples: Vec<Sample>,
    spacing: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub tick: Tick,
    pub nations: BTreeMap<FactionId, Statistics>,
    territory: Territory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Statistics {
    pub age: Age,
    pub cities: usize,
    pub income: i32,
    pub population: u16,
    pub land: u32,
    pub prestige: u32,
    pub wonders: u16,
    pub defeated: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Metric {
    #[default]
    Prestige,
    Income,
    Territory,
    Population,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peak {
    pub index: usize,
    pub tick: Tick,
    pub value: u32,
    pub metric: Metric,
}

impl Metric {
    pub fn value(self, stats: Statistics) -> u32 {
        match self {
            Self::Prestige => stats.prestige,
            Self::Income => stats.income.max(0) as u32,
            Self::Territory => stats.land,
            Self::Population => u32::from(stats.population),
        }
    }
}

impl History {
    pub fn new(world: &World) -> Self {
        Self {
            samples: vec![Sample::capture(world)],
            spacing: INTERVAL,
        }
    }

    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub fn personal_peak(&self, owner: FactionId, metric: Metric) -> Option<Peak> {
        self.samples
            .iter()
            .enumerate()
            .filter_map(|(index, sample)| {
                let stats = *sample.nations.get(&owner)?;
                Some(Peak {
                    index,
                    tick: sample.tick,
                    metric,
                    value: metric.value(stats),
                })
            })
            .max_by_key(|p| (p.value, std::cmp::Reverse(p.index)))
    }

    pub fn sample_due(&self, world: &World) -> bool {
        world.winner.is_some() || world.tick.0.is_multiple_of(self.spacing)
    }

    pub fn observe(&mut self, world: &World) {
        if self.sample_due(world) {
            self.resync(world);
        }
    }

    pub fn resync(&mut self, world: &World) {
        let cut = self.samples.partition_point(|s| s.tick < world.tick);
        self.samples.truncate(cut);
        if self.samples.len() > SEGMENTS {
            self.spacing = self.spacing.saturating_mul(2);
            self.samples = self.samples.drain(..).step_by(2).collect();
        }
        self.samples.push(Sample::capture(world));
    }

    fn nearest(&self, fraction: f32) -> usize {
        let end = self.samples.last().map_or(0, |s| s.tick.0);
        let tick = (end as f32 * fraction.clamp(0., 1.)).round() as u64;
        self.samples
            .iter()
            .enumerate()
            .min_by_key(|(_, s)| s.tick.0.abs_diff(tick))
            .map_or(0, |(i, _)| i)
    }
}

impl Sample {
    fn capture(world: &World) -> Self {
        let nations = world
            .factions
            .iter()
            .map(|(&id, faction)| {
                let totals = Statistics {
                    age: faction.age,
                    cities: world.city_count(id),
                    income: world.commerce_income(id).iter().map(|r| r.earned).sum(),
                    population: world.population_used(id),
                    land: world.territory_percent(id),
                    prestige: world.prestige(id),
                    wonders: world.wonder_points(id),
                    defeated: faction.defeated,
                };
                (id, totals)
            })
            .collect();
        Self {
            tick: world.tick,
            nations,
            territory: Territory::from_world(world),
        }
    }

    pub fn map_svg(&self) -> String {
        self.territory.svg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HOME: FactionId = FactionId(0);

    #[test]
    fn long_matches_preserve_the_opening_and_the_exact_last_tick() {
        let mut world = World::new_skirmish(7, &["Home", "Away"]);
        let mut history = History::new(&world);
        for i in 1..=500 {
            world.tick = Tick(i * INTERVAL);
            history.observe(&world);
        }
        let final_tick = world.tick.next();
        world.tick = final_tick;
        world.winner = Some(HOME);
        history.observe(&world);
        assert!(history.samples().len() <= SEGMENTS + 1);
        for (t, expected) in [(-0.2, Tick(0)), (1., final_tick), (2.4, final_tick)] {
            assert_eq!(history.samples()[history.nearest(t)].tick, expected);
        }
        let mid = history.samples()[history.nearest(0.5)].tick;
        assert!(mid.0.abs_diff(final_tick.0 / 2) <= 4 * INTERVAL);
    }

    #[test]
    fn first_personal_best_is_kept_when_the_rival_leads_the_table() {
        let mut world = World::new_skirmish(17, &["A", "B"]);
        let mut history = History::new(&world);
        let other = FactionId(1);
        world.tick = Tick(INTERVAL);
        world.units.retain(|_, unit| unit.owner == other);
        world.factions.get_mut(&other).unwrap().age = Age::Industrial;
        history.observe(&world);
        for (owner, metric, index) in [
            (HOME, Metric::Population, 0),
            (other, Metric::Population, 0),
            (other, Metric::Prestige, 1),
        ] {
            let score = history.personal_peak(owner, metric).unwrap();
            let point = &history.samples()[index];
            assert_eq!(
                score,
                Peak {
                    index,
                    metric,
                    tick: point.tick,
                    value: metric.value(point.nations[&owner])
                }
            );
        }
        assert_eq!(history.personal_peak(FactionId(2), Metric::Income), None);
    }

    #[test]
    fn picking_the_plot_uses_the_fitted_image_and_ignores_the_gutters() {
        let mut world = World::new_skirmish(3, &["A", "B"]);
        let mut history = History::new(&world);
        for i in 1..=90 {
            world.tick = Tick(INTERVAL * i);
            history.observe(&world);
        }
        for (x, width, index) in [
            (35., 598., 0),
            (165., 598., 22),
            (299., 598., 45),
            (562., 598., 90),
            (217., 434., 45),
        ] {
            assert_eq!(history.index_at(x, (width, 116.)), index);
        }
    }

    #[test]
    fn resync_replaces_divergent_records_and_future_map_claims() {
        let mut world = World::new_skirmish(27, &["Home", "Away"]);
        let mut history = History::new(&world);
        let opening = history.samples()[0].map_svg();
        world.tick = Tick(INTERVAL);
        let valid = world.clone();
        world.map.owners.fill(Some(HOME));
        world.factions.get_mut(&HOME).unwrap().age = Age::Information;
        history.observe(&world);
        assert_ne!(history.samples()[1].map_svg(), opening);
        world.tick = Tick(INTERVAL * 2);
        history.observe(&world);
        history.resync(&valid);
        assert_eq!(history.samples().len(), 2);
        assert_eq!(history.samples()[1].map_svg(), opening);
        assert_eq!(history.peak(Metric::Prestige), valid.prestige(HOME));
    }

    #[test]
    fn samples_keep_the_bank_credits_and_the_nation_totals_at_that_time() {
        let mut world = World::new_skirmish(76, &["Home", "Away"]);
        let mut history = History::new(&world);
        for _ in 0..INTERVAL {
            world.step(&[]);
            history.observe(&world);
        }
        let stats = history.samples()[1].nations[&HOME];
        let total: i32 = world.commerce_income(HOME).iter().map(|r| r.earned).sum();
        assert!(stats.income > history.samples()[0].nations[&HOME].income);
        for (metric, expected) in [
            (Metric::Income, total as u32),
            (Metric::Territory, world.territory_percent(HOME)),
            (Metric::Population, u32::from(world.population_used(HOME))),
            (Metric::Prestige, world.prestige(HOME)),
        ] {
            assert_eq!(metric.value(stats), expected);
            assert!(
                history
                    .graph_svg(metric, 0)
                    .contains(&crate::faction_color(HOME))
            );
        }
    }
}
