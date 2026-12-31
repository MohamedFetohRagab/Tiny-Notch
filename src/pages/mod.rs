pub mod camera;
pub mod clipboard;
pub mod devices;
pub mod music;
pub mod notes;
pub mod notifications;
pub mod pen;
pub mod settings;
pub mod shelf;
pub mod shortcuts;
pub mod timer;
pub mod water;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Music,
    Notifications,
    Devices,
    Pen,
    Timer,
    Water,
    Shortcuts,
    Shelf,
    Clipboard,
    Notes,
    Camera,
    Settings,
}

impl Page {
    pub fn label(&self) -> &'static str {
        match self {
            Page::Music => "Music",
            Page::Notifications => "Notifications",
            Page::Devices => "Devices",
            Page::Pen => "Pen",
            Page::Timer => "Timer",
            Page::Water => "Water",
            Page::Shortcuts => "Apps",
            Page::Shelf => "Shelf",
            Page::Clipboard => "Clipboard",
            Page::Notes => "Notes",
            Page::Camera => "Camera",
            Page::Settings => "Settings",
        }
    }
    pub fn icon(&self) -> crate::icons::Icon {
        match self {
            Page::Music => crate::icons::MUSIC,
            Page::Notifications => crate::icons::BELL,
            Page::Devices => crate::icons::HEADPHONE,
            Page::Pen => crate::icons::PEN,
            Page::Timer => crate::icons::TIMER,
            Page::Water => crate::icons::DROP,
            Page::Shortcuts => crate::icons::GRID,
            Page::Shelf => crate::icons::SAFE,
            Page::Clipboard => crate::icons::CLIPBOARD,
            Page::Notes => crate::icons::NOTE,
            Page::Camera => crate::icons::CAMERA,
            Page::Settings => crate::icons::SETTINGS,
        }
    }
}
