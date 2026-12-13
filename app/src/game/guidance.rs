use super::Controller;
use nsh_core::storage::Storage;

const KEY: &str = "rise.tips";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Guidance {
    On,
    Off,
}

impl Guidance {
    pub(super) fn load() -> Self {
        if Storage::get_item(KEY).as_deref() == Some("off") {
            Self::Off
        } else {
            Self::On
        }
    }

    pub(crate) fn toggle(self) -> Self {
        match self {
            Self::Off => Self::On,
            Self::On => Self::Off,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Off => "Opening guide off",
            Self::On => "Opening guide on",
        }
    }
}

impl Controller {
    pub(crate) fn set_guidance(self, mode: Guidance) {
        self.guidance.set(mode);
        let value = match mode {
            Guidance::On => "on",
            Guidance::Off => "off",
        };
        if Storage::set_item(KEY, value).is_err() {
            self.notice.set(Some(
                "Could not save your guide preference on this device.".into(),
            ));
        }
    }
}
