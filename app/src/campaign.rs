use nsh_core::storage::Storage;
use rise_core::{
    TICKS_PER_SECOND,
    sim::{Chapter, ExpeditionGoal, Objective, Progress},
};

pub(crate) struct Brief {
    pub(crate) title: &'static str,
    pub(crate) story: &'static str,
}

impl Brief {
    pub(crate) const fn for_chapter(chapter: Chapter) -> Self {
        match chapter {
            Chapter::Landfall => Self {
                title: "First Harvest",
                story: "A winter storm has cut the grain fleet off from the Amber Sea. Found a second settlement and put the first harvest under cover.",
            },
            Chapter::Crossroads => Self {
                title: "The Silk Road",
                story: "The fleet has returned to a coast of empty warehouses. Open two markets and bring a rare commodity back into circulation.",
            },
            Chapter::Lifeline => Self {
                title: "The Lantern Isles",
                story: "Fishermen on a distant island have lit their signal fires. Send a scout to the gold ring, settle the bay and reconnect the islands by sea.",
            },
            Chapter::Bridgehead => Self {
                title: "The Northern Crossing",
                story: "The eastern bank lies exposed. Cross the northern bridge, found a city and secure the crossing before the rival army arrives.",
            },
            Chapter::LongWatch => Self {
                title: "The Long Watch",
                story: "Two rival powers have followed the traders into the hills. Fortify the passes and keep your capital until the relief ships arrive.",
            },
            Chapter::Foundries => Self {
                title: "Fires on the Coast",
                story: "Steam has changed the balance of power. Turn ore and oil from the highlands into the foundation of a modern economy.",
            },
            Chapter::Reckoning => Self {
                title: "The Third Standard",
                story: "Three standards fly over the northern forests. Take a rival’s capital and raise a monument to unite the province.",
            },
            Chapter::Assembly => Self {
                title: "The Last Assembly",
                story: "Six nations return to the Amber Sea. Lead the assembly through science, land, wonders or conquest before a rival takes the crown.",
            },
        }
    }
}

pub(crate) fn objective_title(goal: Objective) -> String {
    match goal {
        Objective::Expedition(goal) => expedition_title(goal),
        Objective::Age(age) => format!("Reach the {}", age.label()),
        Objective::Cities(n) => format!("Hold {n} secure cities"),
        Objective::Harvest(n) => format!("Supply {n} staffed farms with a Granary"),
        Objective::Markets(n) => format!("Build Markets in {n} cities"),
        Objective::Trade => "Complete a caravan round trip".into(),
        Objective::Rare => "Connect a rare resource".into(),
        Objective::Fort => "Build a Fort".into(),
        Objective::Allegiance => "Research Allegiance".into(),
        Objective::Survive(seconds) => format!("Hold out for {} minutes", seconds / 60),
        Objective::Oil => "Build an Oil Well".into(),
        Objective::Smelting(n) => format!("Boost {n} Mines with a Smelter"),
        Objective::Capital => "Annex a rival capital".into(),
        Objective::Wonders(n) => format!("Earn {n} wonder points"),
    }
}

fn expedition_title(goal: ExpeditionGoal) -> String {
    match goal {
        ExpeditionGoal::Settlement => "Found a city inside the gold ring".into(),
        ExpeditionGoal::Fort => "Build a Fort inside the ring".into(),
        ExpeditionGoal::Fishing(n) => format!("Fish {n} shoals at once"),
        ExpeditionGoal::Shipping => "Complete an inter-island trade route".into(),
        ExpeditionGoal::Hold(seconds) => format!(
            "Hold the ring with {} troops for {seconds}s",
            rise_core::sim::BRIDGE_GUARDS
        ),
    }
}

fn expedition_hint(goal: ExpeditionGoal) -> &'static str {
    match goal {
        ExpeditionGoal::Settlement => {
            "Scout the gold ring. Use a citizen to found a city inside it. Units cross water automatically."
        }
        ExpeditionGoal::Fort => {
            "Use the builder from the new city. Place a Fort in the ring at least two tiles from the city."
        }
        ExpeditionGoal::Fishing(_) => {
            "Use a citizen to build a Harbor on a highlighted shore. Train two fishing boats there."
        }
        ExpeditionGoal::Shipping => {
            "Build a Harbor on the new island. Train a Trade Ship and protect it through one round trip."
        }
        ExpeditionGoal::Hold(_) => {
            "Rally troops from a Barracks to the ring. Enemy troops, too few guards or losing either site resets the clock."
        }
    }
}

fn advancement_hint(age: rise_core::Age) -> &'static str {
    if age == rise_core::Age::Classical {
        "Research Civic and Science in the Library, then advance to Classical."
    } else {
        "Use the Library to advance. Add mines for metal and sell surplus goods at a Market."
    }
}

pub(crate) fn objective_hint(goal: Objective) -> &'static str {
    match goal {
        Objective::Expedition(goal) => expedition_hint(goal),
        Objective::Age(age) => advancement_hint(age),
        Objective::Cities(_) => {
            "Research Civic, then select a citizen and build a City at least six tiles from other cities."
        }
        Objective::Harvest(_) => {
            "Add a Granary near your capital. Use an idle builder to keep your farms staffed."
        }
        Objective::Markets(_) => {
            "Use a citizen to found a second city. Build a Market within six tiles of each city."
        }
        Objective::Trade => {
            "Train a Caravan at a Market. It travels between your cities automatically."
        }
        Objective::Rare => {
            "Train a Merchant at a Market, then right-click a rare resource to establish a post."
        }
        Objective::Fort => {
            "Reach Medieval, research Military twice, then use a citizen to build a Fort."
        }
        Objective::Allegiance => "Build a Watchtower and select it to start Allegiance research.",
        Objective::Survive(_) => {
            "Protect the capital with infantry and towers. Retake it before the occupation deadline."
        }
        Objective::Oil => "Select a citizen and place an Oil Well near the oil drop on the map.",
        Objective::Smelting(_) => "Build a Smelter and two Mines close to the same city.",
        Objective::Capital => "Breach a capital, move infantry close and hold it until annexation.",
        Objective::Wonders(_) => {
            "Open Wonders and choose a monument. Each is unique across the world."
        }
    }
}

pub(crate) fn progress_label(p: Progress) -> String {
    let goal = objective_title(p.objective);
    if p.complete() {
        format!("✓  {goal}")
    } else if let Objective::Survive(seconds)
    | Objective::Expedition(ExpeditionGoal::Hold(seconds)) = p.objective
    {
        let left = seconds - p.amount;
        format!("{goal}  ·  {}:{:02} left", left / 60, left % 60)
    } else if p.objective.target() > 1 {
        format!("{goal}  ·  {}/{}", p.amount, p.objective.target())
    } else {
        goal
    }
}

fn key(chapter: Chapter) -> String {
    let name = match chapter {
        Chapter::Landfall => "0",
        Chapter::Crossroads => "1",
        Chapter::LongWatch => "2",
        Chapter::Foundries => "3",
        Chapter::Reckoning => "4",
        Chapter::Assembly => "5",
        Chapter::Lifeline => "isles",
        Chapter::Bridgehead => "crossing",
    };
    format!("rise.amber.{name}")
}

pub(crate) fn best(chapter: Chapter) -> Option<u64> {
    Storage::get_item(&key(chapter))?.parse().ok()
}

pub(crate) fn recommended() -> Chapter {
    Chapter::ALL
        .into_iter()
        .find(|&c| best(c).is_none())
        .unwrap_or(Chapter::Assembly)
}

pub(crate) fn record(chapter: Chapter, tick: u64) -> Result<(), &'static str> {
    if best(chapter).is_none_or(|previous| tick < previous) {
        Storage::set_item(key(chapter), tick.to_string())
            .map_err(|_| "Could not save your medal. Device storage is full.")?;
    }
    Ok(())
}

pub(crate) fn medal(chapter: Chapter, tick: u64) -> String {
    let seconds = tick.div_ceil(u64::from(TICKS_PER_SECOND));
    let gold = u64::from(chapter.scenario().gold_minutes) * 60;
    let award = if seconds <= gold {
        "Gold"
    } else if seconds <= gold * 3 / 2 {
        "Silver"
    } else {
        "Bronze"
    };
    format!("{award}  ·  {:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    use nsh_core::{ApproxTextEngine, Core, Points, Size, element::Root, prelude::*};

    #[test]
    fn gold_includes_the_deadline_and_a_later_finish_cannot_replace_the_best_run() {
        let mut core = Core::new(ApproxTextEngine, Size::new(Points(900.), Points(700.)));
        core.mount_root(&Root::new::<Results>(|| ()));
        let batch = core.commit().expect("results view");
        assert!(crate::test_ui::text_node(&batch, "Recorded").is_some());
    }

    #[component]
    fn Results() -> impl IntoElement {
        let chapter = Chapter::Landfall;
        let limit = u64::from(chapter.scenario().gold_minutes * 60 * TICKS_PER_SECOND);
        for (tick, award) in [
            (limit * 2, "Bronze"),
            (limit + 1, "Silver"),
            (limit, "Gold"),
        ] {
            assert!(medal(chapter, tick).starts_with(award));
            record(chapter, tick).unwrap();
        }
        record(chapter, limit + 1).unwrap();
        assert_eq!(best(chapter), Some(limit));
        assert_eq!(recommended(), Chapter::Crossroads);
        Storage::remove_item(&key(chapter));
        text("Recorded")
    }
}
