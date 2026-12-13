use crate::{
    Command, FactionId, Order, ResourceKind, UnitKind, World, sim::Unit, vision::KnownDeposit,
};

pub(super) fn assignments(
    world: &World,
    owner: FactionId,
    purchase: Option<&Command>,
    shelter: &super::shelter::Plan,
) -> Vec<Command> {
    let mut actions = Vec::new();
    let mut gatherers = [0u32; ResourceKind::ALL.len()];
    let builder = match purchase {
        Some(Command::Construct { builder, .. }) => Some(*builder),
        _ => None,
    };
    let workers = world.units.values().filter(|u| {
        u.owner == owner && u.hp > 0 && Some(u.id) != builder && !shelter.evacuating(u.id)
    });
    for worker in workers.clone() {
        if let Order::Gather(node) = worker.order
            && let Some(site) = world.known_deposits(owner).find(|site| site.id == node)
        {
            gatherers[site.kind as usize] += 1;
        }
    }
    let mut vacancies = Vec::new();
    for idle in workers.filter(|u| u.order == Order::Idle) {
        if idle.kind == UnitKind::Citizen {
            if let Some(node) = deposit(world, idle, &gatherers, &shelter.threats) {
                gatherers[node.kind as usize] += 1;
                actions.push(Command::Gather {
                    units: vec![idle.id],
                    node: node.id,
                });
            } else {
                vacancies.push(idle);
            }
        }
        if idle.kind == UnitKind::Merchant
            && let Some(site) = world
                .discovered_rares(owner)
                .filter(|site| !shelter.threats.exposed(site.pos))
                .min_by_key(|site| idle.pos.distance_sq(site.pos))
        {
            actions.push(Command::DeployMerchant {
                merchant: idle.id,
                site: site.id,
            });
        }
    }
    staff_workplaces(world, owner, vacancies, &mut actions, &shelter.threats);
    actions
}

fn staff_workplaces(
    world: &World,
    owner: FactionId,
    mut workers: Vec<&Unit>,
    actions: &mut Vec<Command>,
    threats: &super::hazards::Hazards,
) {
    if workers.is_empty() {
        return;
    }
    let sites = world.buildings.values().filter(|b| {
        b.owner == owner
            && b.hp > 0
            && b.kind.worker_resource().is_some()
            && !threats.exposed(b.center())
    });
    for site in sites {
        let Some(slots) = world.worker_slots(site.id).filter(|s| s.available() > 0) else {
            continue;
        };
        workers.sort_by_key(|u| (u.pos.distance_sq(site.center()), u.id));
        let n = slots.available().min(workers.len());
        let units = workers.drain(..n).map(|u| u.id).collect();
        actions.push(Command::Work {
            units,
            building: site.id,
        });
        if workers.is_empty() {
            break;
        }
    }
}

fn deposit(
    world: &World,
    worker: &Unit,
    gatherers: &[u32],
    threats: &super::hazards::Hazards,
) -> Option<KnownDeposit> {
    let owner = worker.owner;
    let stock = world.factions[&owner].resources;
    world
        .known_deposits(owner)
        .filter(|node| {
            let (x, y) = node.pos.to_tile();
            node.remaining != Some(0)
                && !threats.exposed(node.pos)
                && worker.pos.distance_sq(node.pos) <= i64::from(16 * crate::FIXED_SCALE).pow(2)
                && world.map.owner_at(x, y).is_none_or(|id| id == owner)
        })
        .min_by_key(|node| {
            let priority = match node.kind {
                ResourceKind::Metal => 2,
                ResourceKind::Food | ResourceKind::Timber => 0,
                ResourceKind::Wealth | ResourceKind::Knowledge | ResourceKind::Oil => 3,
            };
            (
                priority + gatherers[node.kind as usize],
                stock.amount(node.kind),
                worker.pos.distance_sq(node.pos),
                node.id,
            )
        })
}
