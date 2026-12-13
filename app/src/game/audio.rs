use super::{Controller, HudState};
use nsh_core::{JsonValue, storage::Storage};
use rise_core::{Command, ManagementOrder};

const PREFS: &str = "rise.audio.v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Track {
    Music,
    Effects,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Audio {
    music: bool,
    effects: bool,
    serial: u32,
    cue: Cue,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Cue {
    Opening,
    Select,
    Order,
    Build,
    Denied,
    Alarm,
    Discovery,
    Age,
    Arrival,
    Victory,
    Loss,
}

impl Cue {
    fn name(self) -> &'static str {
        match self {
            Self::Opening => "opening",
            Self::Select => "select",
            Self::Order => "order",
            Self::Build => "build",
            Self::Denied => "denied",
            Self::Alarm => "alarm",
            Self::Discovery => "discovery",
            Self::Age => "age",
            Self::Arrival => "arrival",
            Self::Victory => "victory",
            Self::Loss => "loss",
        }
    }

    pub(super) fn feedback(command: Option<&Command>) -> Self {
        match command {
            Some(
                Command::Construct { .. }
                | Command::Build { .. }
                | Command::BuildWonder { .. }
                | Command::Manage(ManagementOrder::Staff(rise_core::Staffing::NewSite { .. })),
            ) => Self::Build,
            Some(_) => Self::Order,
            None => Self::Select,
        }
    }
}

fn change(before: &HudState, after: &HudState) -> Option<Cue> {
    if before.winner.is_none() && after.winner.is_some() {
        return Some(if after.player_won {
            Cue::Victory
        } else {
            Cue::Loss
        });
    }
    if !before.standings.defeated && after.standings.defeated {
        return Some(Cue::Loss);
    }
    if before.standings.alert.map(|a| a.message) != after.standings.alert.map(|a| a.message)
        && after.standings.alert.is_some()
    {
        return Some(Cue::Alarm);
    }
    if after.age > before.age
        || after.wonder_points > before.wonder_points
        || after
            .standings
            .milestones_since(&before.standings)
            .next()
            .is_some()
    {
        return Some(Cue::Age);
    }
    if after.tech != before.tech {
        return Some(Cue::Discovery);
    }
    (after.pop_used > before.pop_used || after.cities.0 > before.cities.0).then_some(Cue::Arrival)
}

impl Audio {
    pub(super) fn load() -> Self {
        let value = Storage::get_item(PREFS);
        let setting = value.as_deref().unwrap_or("both");
        Self {
            music: !matches!(setting, "effects" | "mute"),
            effects: !matches!(setting, "music" | "mute"),
            serial: 0,
            cue: Cue::Opening,
        }
    }

    fn preference(self) -> &'static str {
        match (self.music, self.effects) {
            (true, true) => "both",
            (true, false) => "music",
            (false, true) => "effects",
            (false, false) => "mute",
        }
    }

    pub(crate) fn label(self, track: Track) -> &'static str {
        match track {
            Track::Music if self.music => "Music on",
            Track::Music => "Music off",
            Track::Effects if self.effects => "Sound effects on",
            Track::Effects => "Sound effects off",
        }
    }
}

fn accent(hit: rise_render::battle::ImpactSound) -> JsonValue {
    use rise_core::sim::Impact;
    use rise_render::battle::Trail;
    let sound = match (hit.impact, hit.trail) {
        (Impact::Breached, _) => "collapse",
        (Impact::Destroyed, _) | (Impact::Hit, Trail::Heavy) => "crash",
        (Impact::Hit, Trail::Contact) => "clash",
        (Impact::Hit, Trail::Arc) => "thud",
        (Impact::Hit, Trail::Flash) => "crack",
    };
    serde_json::json!({"time":hit.time.0,"pan":hit.pan,"sound":sound})
}

impl Controller {
    pub(crate) fn soundtrack(self) -> JsonValue {
        let audio = self.audio.get();
        self.hud.with(|hud| {
            let finished = hud.winner.is_some() || hud.standings.defeated;
            let scene = (audio.effects
                && !finished
                && !self.paused.get()
                && !hud.map.expanded()
                && self.panel.get() == super::Panel::Battlefield)
                .then(|| {
                    let sound = hud.sound;
                    serde_json::json!({
                        "water":sound.water,
                        "forest":sound.forest,
                        "work":sound.work,
                        "impact":sound.impact.map(accent),
                    })
                });
            serde_json::json!({
                "music": audio.music,
                "effects": audio.effects,
                "serial": audio.serial,
                "cue": audio.cue.name(),
                "alert": hud.standings.alert.is_some(),
                "finished": finished,
                "scene": scene,
            })
        })
    }

    pub(crate) fn toggle_track(self, track: Track) {
        let mut audio = self.audio.get();
        match track {
            Track::Music => audio.music = !audio.music,
            Track::Effects => audio.effects = !audio.effects,
        }
        if Storage::set_item(PREFS, audio.preference()).is_err() {
            self.notice.set(Some(
                "Audio preferences could not be saved on this device.".into(),
            ));
        }
        self.audio.set(audio);
        if track == Track::Effects && audio.effects {
            self.play(Cue::Select);
        }
    }

    pub(super) fn play(self, cue: Cue) {
        self.audio.update(|a| {
            a.serial = a.serial.wrapping_add(1);
            a.cue = cue;
        });
    }

    pub(super) fn report(self, state: &mut super::MatchState) {
        let next = self
            .hud
            .with_untracked(|before| state.update_hud(&before.standings));
        if let Some(cue) = self.hud.with(|before| change(before, &next)) {
            self.play(cue);
        }
        self.hud.set(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rise_core::Age;

    #[test]
    fn signals_only_fire_once_and_prioritize_the_result_over_growth() {
        let opening = HudState::default();
        let mut next = opening.clone();
        next.pop_used += 1;
        assert_eq!(change(&opening, &next), Some(Cue::Arrival));
        next.tech.civic += 1;
        assert_eq!(change(&opening, &next), Some(Cue::Discovery));
        next.age = Age::Classical;
        assert_eq!(change(&opening, &next), Some(Cue::Age));
        next.winner = Some("You".into());
        next.player_won = true;
        assert_eq!(change(&opening, &next), Some(Cue::Victory));
        assert_eq!(change(&next, &next), None);
    }
}
