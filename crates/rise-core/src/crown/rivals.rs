use super::{House, Province, REQUIRED_PROVINCES, Reign, Rival, Yield};
use crate::rng::Rng;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Advance {
    pub rival: Rival,
    pub from: Province,
    pub to: Province,
}

impl Reign {
    pub fn plans(&self) -> impl Iterator<Item = Advance> {
        let mut rivals = Rival::ALL;
        if self.season.is_multiple_of(2) {
            rivals.reverse();
        }
        let mut rng = Rng::from_seed(self.seed.wrapping_add(u64::from(self.season)));
        let mut claimed = None;
        rivals
            .map(|rival| {
                let step = self.advance(rival, claimed, &mut rng)?;
                claimed = Some(step.to);
                Some(step)
            })
            .into_iter()
            .flatten()
            .filter(move |plan| {
                self.ruler(plan.to) != Some(House::Player) || self.truce(plan.rival) == 0
            })
    }

    fn advance(&self, rival: Rival, claimed: Option<Province>, rng: &mut Rng) -> Option<Advance> {
        if self.outcome.is_some() {
            return None;
        }
        let house = House::Rival(rival);
        let holdings = self.provinces(house).count();
        Province::ALL
            .into_iter()
            .filter(|&to| {
                Some(to) != claimed && to.home().is_none() && self.ruler(to) != Some(house)
            })
            .filter_map(|to| {
                let from = to.neighbors().find(|&p| self.ruler(p) == Some(house))?;
                let score = self.priority(to, holdings) + rng.below(18) as i32;
                Some((score, Advance { rival, from, to }))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, step)| step)
    }

    fn priority(&self, to: Province, holdings: usize) -> i32 {
        let mut score = match self.ruler(to) {
            None => 12,
            Some(owner) if Some(owner) == self.claim => 22,
            Some(owner) => self.provinces(owner).count() as i32,
        };
        if to.spec().yield_kind == Yield::Port {
            score += 4;
        }
        if to == Province::Meridian {
            score += if holdings + 1 >= REQUIRED_PROVINCES {
                20
            } else {
                -8
            };
        }
        score
    }

    pub fn threat(&self, place: Province) -> Option<Advance> {
        self.plans().find(|step| step.to == place)
    }
}
