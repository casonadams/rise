use std::cell::Cell;
use web_sys::HtmlImageElement;

#[derive(Clone, Copy)]
enum Loading {
    Unused,
    Requested,
    Ready(u32),
    Missing,
}

pub(super) struct Picture {
    path: &'static str,
    image: HtmlImageElement,
    state: Cell<Loading>,
}

impl Picture {
    pub(super) fn new(path: &'static str) -> Option<Self> {
        match HtmlImageElement::new() {
            Ok(image) => Some(Self {
                path,
                image,
                state: Cell::new(Loading::Unused),
            }),
            Err(error) => {
                web_sys::console::error_1(&error);
                None
            }
        }
    }

    pub(super) fn get(&self) -> Option<(&HtmlImageElement, u32)> {
        match self.state.get() {
            Loading::Unused => {
                self.state.set(Loading::Requested);
                self.image.set_src(self.path);
                None
            }
            Loading::Requested if self.image.complete() => {
                let width = self.image.natural_width();
                if width == 0 {
                    self.state.set(Loading::Missing);
                    web_sys::console::warn_2(&"Image unavailable".into(), &self.path.into());
                    return None;
                }
                self.state.set(Loading::Ready(width));
                Some((&self.image, width))
            }
            Loading::Ready(width) => Some((&self.image, width)),
            Loading::Missing | Loading::Requested => None,
        }
    }
}
