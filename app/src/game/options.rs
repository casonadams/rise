use super::Controller;
use nsh_core::{JsonValue, storage::Storage};
use rise_render::presentation::{HealthBars, Identity, Motion, Presentation};
use serde::{Deserialize, Serialize};

const KEY: &str = "rise.view.v1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum EdgePan {
    #[default]
    Off,
    On,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum PanSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    pub(super) display: Presentation,
    speed: PanSpeed,
    edge: EdgePan,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Setting {
    Camera,
    Edge,
    Motion,
    Bars,
    Numbers,
}

impl Options {
    pub(super) fn load() -> Result<Self, &'static str> {
        let Some(value) = Storage::get_item(KEY) else {
            return Ok(Self::default());
        };
        serde_json::from_str(&value)
            .map_err(|_| "Could not read display settings. Defaults are in use.")
    }

    fn save(self) -> Result<(), &'static str> {
        let value =
            serde_json::to_string(&self).map_err(|_| "Could not encode display settings.")?;
        Storage::set_item(KEY, value).map_err(|_| "Could not save display settings on this device.")
    }

    pub(crate) fn panning(self, map: rise_render::MapMode) -> JsonValue {
        let pixels = match self.speed {
            PanSpeed::Slow => 350,
            PanSpeed::Normal => 580,
            PanSpeed::Fast => 900,
        };
        JsonValue::Array(vec![
            pixels.into(),
            (self.edge == EdgePan::On && !map.expanded()).into(),
        ])
    }

    pub(crate) fn value(self, setting: Setting) -> &'static str {
        match setting {
            Setting::Camera => self.speed.choice().0,
            Setting::Edge => self.edge.choice().0,
            Setting::Motion => motion(self.display.motion).0,
            Setting::Bars => health(self.display.health).0,
            Setting::Numbers => identity(self.display.identity).0,
        }
    }

    fn cycle(&mut self, setting: Setting) {
        match setting {
            Setting::Camera => self.speed = self.speed.choice().1,
            Setting::Edge => self.edge = self.edge.choice().1,
            Setting::Motion => self.display.motion = motion(self.display.motion).1,
            Setting::Bars => self.display.health = health(self.display.health).1,
            Setting::Numbers => self.display.identity = identity(self.display.identity).1,
        }
    }
}

impl PanSpeed {
    fn choice(self) -> (&'static str, Self) {
        match self {
            Self::Slow => ("Slow", Self::Normal),
            Self::Normal => ("Normal", Self::Fast),
            Self::Fast => ("Fast", Self::Slow),
        }
    }
}

impl EdgePan {
    fn choice(self) -> (&'static str, Self) {
        match self {
            Self::Off => ("Off", Self::On),
            Self::On => ("On", Self::Off),
        }
    }
}

fn motion(value: Motion) -> (&'static str, Motion) {
    match value {
        Motion::System => ("Use device", Motion::Reduced),
        Motion::Reduced => ("Reduced", Motion::Full),
        Motion::Full => ("Full", Motion::System),
    }
}

fn health(value: HealthBars) -> (&'static str, HealthBars) {
    match value {
        HealthBars::Automatic => ("Automatic", HealthBars::Always),
        HealthBars::Always => ("Always", HealthBars::Selected),
        HealthBars::Selected => ("Selected", HealthBars::Automatic),
    }
}

fn identity(value: Identity) -> (&'static str, Identity) {
    match value {
        Identity::Colors => ("Off", Identity::Numbered),
        Identity::Numbered => ("On", Identity::Colors),
    }
}

impl Controller {
    pub(crate) fn change_setting(self, setting: Setting) {
        let mut options = self.options.get();
        options.cycle(setting);
        self.update_options(options);
    }

    pub(crate) fn update_options(self, options: Options) {
        self.notice.set(options.save().err().map(String::from));
        self.options.set(options);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, Points, Size, element::Root, prelude::*};
    use rise_render::MapMode;

    #[test]
    fn display_preferences_persist_and_edge_movement_stops_on_the_chart() {
        let mut core = Core::new(ApproxTextEngine, Size::new(Points(1024.), Points(768.)));
        core.mount_root(&Root::new::<Preferences>(|| ()));
        let batch = core.commit().unwrap();
        assert!(crate::test_ui::text_node(&batch, "Saved").is_some());
    }

    #[component]
    fn Preferences() -> impl IntoElement {
        let mut settings = Options::default();
        let home = settings;
        for item in [
            Setting::Camera,
            Setting::Edge,
            Setting::Bars,
            Setting::Numbers,
            Setting::Motion,
        ] {
            settings.cycle(item);
            assert_ne!(settings.value(item), home.value(item));
        }
        settings.save().unwrap();
        let restored = Options::load().unwrap();
        assert_eq!(settings, restored);
        assert_eq!(
            restored.panning(MapMode::Inset),
            serde_json::json!([900, true])
        );
        assert_eq!(
            restored.panning(MapMode::Resources),
            serde_json::json!([900, false])
        );
        for (item, clicks) in [
            (Setting::Camera, 2),
            (Setting::Edge, 1),
            (Setting::Bars, 2),
            (Setting::Numbers, 1),
            (Setting::Motion, 2),
        ] {
            for _ in 0..clicks {
                settings.cycle(item);
            }
        }
        assert_eq!(settings, home);
        Storage::remove_item(KEY);
        text("Saved")
    }
}
