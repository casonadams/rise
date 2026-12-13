use super::World;
use crate::{FactionId, ResourceKind};
pub const AID_SIZE: i32 = 100;
pub const AID_GOODS: [ResourceKind; 5] = [
    ResourceKind::Food,
    ResourceKind::Timber,
    ResourceKind::Metal,
    ResourceKind::Wealth,
    ResourceKind::Oil,
];
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum Teams {
    #[default]
    FreeForAll,
    TwoSides,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Side(u8);

impl Teams {
    pub fn players_at_start(self, count: usize) -> usize {
        match self {
            Self::FreeForAll => count.max(2),
            Self::TwoSides => count.max(4).next_multiple_of(2),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FreeForAll => "Free for all",
            Self::TwoSides => "Two teams",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::FreeForAll => Self::TwoSides,
            Self::TwoSides => Self::FreeForAll,
        }
    }

    pub(super) const fn side(self, owner: FactionId) -> Side {
        match self {
            Self::FreeForAll => Side(owner.0),
            Self::TwoSides => Side(owner.0 % 2),
        }
    }

    pub fn allied(self, a: FactionId, b: FactionId) -> bool {
        self.side(a) == self.side(b)
    }
}

impl World {
    pub fn allied(&self, a: FactionId, b: FactionId) -> bool {
        self.settings.teams.allied(a, b)
    }

    pub fn side_members(&self, owner: FactionId) -> impl Iterator<Item = FactionId> + '_ {
        self.factions
            .values()
            .filter(move |f| !f.defeated && self.allied(f.id, owner))
            .map(|f| f.id)
    }

    pub fn urgent_need(&self, recipient: FactionId) -> Option<ResourceKind> {
        use crate::Age;
        let f = self.factions.get(&recipient).filter(|f| !f.defeated)?;
        AID_GOODS
            .into_iter()
            .filter(|resource| match resource {
                ResourceKind::Food | ResourceKind::Timber | ResourceKind::Wealth => true,
                ResourceKind::Metal => f.age >= Age::Classical,
                ResourceKind::Oil => f.age >= Age::Industrial,
                ResourceKind::Knowledge => false,
            })
            .min_by_key(|&r| f.resources.amount(r))
            .filter(|&r| f.resources.amount(r) < AID_SIZE / 2)
    }

    pub fn can_send_aid(
        &self,
        sender: FactionId,
        recipient: FactionId,
        resource: ResourceKind,
    ) -> bool {
        self.can_act(sender)
            && self.can_act(recipient)
            && sender != recipient
            && self.allied(sender, recipient)
            && AID_GOODS.contains(&resource)
            && self.factions[&sender].resources.amount(resource) >= AID_SIZE
            && self.factions[&recipient].resources.amount(resource) <= i32::MAX - AID_SIZE
    }

    pub(super) fn send_aid(
        &mut self,
        sender: FactionId,
        recipient: FactionId,
        resource: ResourceKind,
        report: &mut super::TickReport,
    ) {
        if !self.can_send_aid(sender, recipient, resource) {
            return;
        }
        report.events.push((
            sender,
            super::Event::Aid {
                recipient,
                resource,
            },
        ));
        for (id, delta) in [(sender, -AID_SIZE), (recipient, AID_SIZE)] {
            if let Some(side) = self.factions.get_mut(&id) {
                side.resources.add_kind(resource, delta);
            }
        }
    }

    pub fn won(&self, owner: FactionId) -> bool {
        self.winner.is_some_and(|winner| self.allied(winner, owner))
            && self.factions.contains_key(&owner)
    }
}

#[cfg(test)]
mod tests;
