//! Windows integration, split by responsibility (Stage 2 mechanical
//! split of the former 2,900-line win.rs; zero behavior change).
//! Real implementation on Windows, inert stubs elsewhere so
//! `cargo check` on Linux still works.
#[cfg(not(windows))]
use crate::state::*;
#[cfg(not(windows))]
use std::sync::mpsc::{Receiver, Sender};

mod camera;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod common;
#[cfg(windows)]
mod devices;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod notifications;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod window;

pub use camera::*;
#[cfg(windows)]
pub use clipboard::*;
#[cfg(windows)]
pub use devices::*;
#[cfg(windows)]
pub use media::*;
#[cfg(windows)]
pub use notifications::*;
#[cfg(windows)]
pub use shell::*;
#[cfg(windows)]
pub use system::*;
#[cfg(windows)]
pub use tray::*;
#[cfg(windows)]
pub use window::*;

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn screen_width() -> i32 {
        1920
    }
    pub fn screen_height() -> i32 {
        1080
    }
    pub fn cursor_pos() -> Option<(i32, i32)> {
        None
    }
    pub fn idle_secs() -> u64 {
        0
    }
    pub fn clock_parts(_format: &str) -> String {
        "--:--".into()
    }
    pub fn dpi_scale() -> f32 {
        1.0
    }
    pub fn install_hit_test(_hwnd: isize) {}
    pub fn set_pill_hit_rect(_l: i32, _t: i32, _r: i32, _b: i32) {}
    pub fn update_click_through(
        _hwnd: isize,
        _inside: bool,
        _l: i32,
        _t: i32,
        _r: i32,
        _b: i32,
        _radius: i32,
        _shoulder: i32,
    ) {
    }
    pub fn set_start_with_windows(_: bool) {}
    pub fn start_with_windows_enabled() -> bool {
        false
    }
    pub fn spawn_clipboard(_: Sender<ClipState>, _: Receiver<ClipCmd>) {}
    pub fn spawn_media(_: Sender<MediaState>, _: Receiver<MediaCmd>) {}
    pub fn spawn_notifications(_: Sender<NotifState>, _: Receiver<NotifCmd>) {}
    pub fn spawn_devices(_: Sender<Vec<DeviceItem>>, _: Receiver<DeviceCmd>) {}
    pub fn spawn_system(_: Sender<SysEvent>) {}
    pub fn already_running() -> bool {
        false
    }
    pub fn spawn_tray(_: Sender<TrayCmd>) {}
    pub fn hide_from_taskbar(_hwnd: isize) -> bool {
        true
    }
    pub fn beep() {}
    pub fn local_utc_offset_secs() -> i64 {
        0
    }
    pub fn local_stamp() -> String {
        "00000000-000000".into()
    }
    pub fn pick_folder() -> Option<String> {
        None
    }
    pub fn open_folder(_path: &str) {}

    pub fn pick_program() -> Option<String> {
        None
    }
    pub fn pick_gif() -> Option<String> {
        None
    }
    pub fn app_icon_rgba(_path: &str) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
    pub fn installed_apps() -> Vec<(String, String)> {
        Vec::new()
    }
    pub fn launch_program(_path: &str) {}
    pub fn start_file_drag(_path: &std::path::Path) {}
    pub fn set_acrylic(_hwnd: isize, _enabled: bool) {}
}

#[cfg(not(windows))]
pub use imp::*;
