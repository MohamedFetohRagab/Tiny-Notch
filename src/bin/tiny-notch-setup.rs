//! Tiny Notch setup: a small self-contained installer/uninstaller.
//! Installs to %LOCALAPPDATA%\Programs\TinyNotch (no admin needed),
//! creates a Start Menu shortcut, registers an entry in Windows
//! Settings > Apps so it uninstalls like a real program, and can
//! enable start-with-Windows. The same binary copied as
//! uninstall.exe (or run with --uninstall) removes everything.

#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui;
use std::path::PathBuf;

const APP_EXE: &[u8] = include_bytes!(env!("TINY_NOTCH_EXE"));
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn install_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Programs").join("TinyNotch")
}
fn shortcut_path() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Tiny Notch.lnk")
}
fn config_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("TinyNotch")
}
// Pre-rename (Tony Notch, <= v18) locations, cleaned/migrated
// on install so the old copy does not linger or auto-start.
fn old_install_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("Programs").join("TonyNotch")
}
fn old_shortcut_path() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Tony Notch.lnk")
}
fn old_config_dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("TonyNotch")
}
fn cleanup_old_install() {
    let _ = std::fs::remove_file(old_shortcut_path());
    let _ = std::fs::remove_dir_all(old_install_dir());
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::System::Registry::*;
        let _ = RegDeleteTreeW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TonyNotch"),
        );
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            None,
            KEY_SET_VALUE,
            &mut key,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(key, w!("TonyNotch"));
            let _ = RegCloseKey(key);
        }
    }
}

// ---------- v20 professional installer wizard ----------
// Multi-step setup explaining what Tiny Notch is, why it was
// made, what it does, where it installs and which options are
// on, with real progress while installing. Same self-contained
// binary; uninstall mode gets the same wizard treatment.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Welcome,
    Features,
    Options,
    Installing,
    Finish,
}

struct SetupApp {
    uninstall_mode: bool,
    step: Step,
    start_with_windows: bool,
    start_menu_shortcut: bool,
    launch_after: bool,
    progress: f32,
    progress_label: String,
    status: String,
    error: Option<String>,
    icon: Option<egui::TextureHandle>,
    work_rx: Option<std::sync::mpsc::Receiver<WorkMsg>>,
}

enum WorkMsg {
    Progress(f32, String),
    Done(Result<String, String>),
}

const ACCENT: egui::Color32 = egui::Color32::from_rgb(56, 189, 248);
const INK: egui::Color32 = egui::Color32::from_rgb(15, 23, 42);
const DIM: egui::Color32 = egui::Color32::from_rgb(71, 85, 105);
const SIDEBAR: egui::Color32 = egui::Color32::from_rgb(8, 12, 24);

impl SetupApp {
    fn new(uninstall_mode: bool, ctx: &egui::Context) -> Self {
        let icon = image::load_from_memory(include_bytes!("../../assets/icon/icon-128.png"))
            .ok()
            .map(|img| {
                let img = img.to_rgba8();
                let (w, h) = img.dimensions();
                ctx.load_texture(
                    "setup-icon",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [w as usize, h as usize],
                        img.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                )
            });
        Self {
            uninstall_mode,
            step: Step::Welcome,
            start_with_windows: true,
            start_menu_shortcut: true,
            launch_after: true,
            progress: 0.0,
            progress_label: String::new(),
            status: String::new(),
            error: None,
            icon,
            work_rx: None,
        }
    }

    fn steps(&self) -> &'static [(&'static str, Step)] {
        if self.uninstall_mode {
            &[
                ("Welcome", Step::Welcome),
                ("Removing", Step::Installing),
                ("Finish", Step::Finish),
            ]
        } else {
            &[
                ("Welcome", Step::Welcome),
                ("Features", Step::Features),
                ("Options", Step::Options),
                ("Installing", Step::Installing),
                ("Finish", Step::Finish),
            ]
        }
    }

    fn start_work(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel::<WorkMsg>();
        self.work_rx = Some(rx);
        self.step = Step::Installing;
        self.progress = 0.0;
        self.error = None;
        let uninstall_mode = self.uninstall_mode;
        let (start, shortcut, launch) = (
            self.start_with_windows,
            self.start_menu_shortcut,
            self.launch_after,
        );
        std::thread::spawn(move || {
            let mut report = |frac: f32, label: &str| {
                let _ = tx.send(WorkMsg::Progress(frac, label.to_string()));
                // Let the progress bar be seen even though the
                // real work is fast.
                std::thread::sleep(std::time::Duration::from_millis(220));
            };
            let result = if uninstall_mode {
                report(0.15, "Closing Tiny Notch…");
                report(0.45, "Removing shortcut and Windows entry…");
                report(0.75, "Removing settings…");
                let r = uninstall();
                report(1.0, "Done");
                r
            } else {
                install_with_progress(start, shortcut, launch, &mut report)
            };
            let _ = tx.send(WorkMsg::Done(result));
        });
    }

    fn poll_work(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.work_rx {
            loop {
                match rx.try_recv() {
                    Ok(WorkMsg::Progress(frac, label)) => {
                        self.progress = frac;
                        self.progress_label = label;
                    }
                    Ok(WorkMsg::Done(result)) => {
                        match result {
                            Ok(msg) => self.status = msg,
                            Err(e) => self.error = Some(e),
                        }
                        self.step = Step::Finish;
                        self.work_rx = None;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.work_rx = None;
                        break;
                    }
                }
            }
            ctx.request_repaint();
        }
    }
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(22.0).strong().color(INK));
    ui.add_space(6.0);
}
fn body(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(13.5).color(DIM));
    ui.add_space(8.0);
}
fn feature_row(ui: &mut egui::Ui, title: &str, desc: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("●").size(9.0).color(ACCENT));
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(title).size(13.5).strong().color(INK));
            ui.label(egui::RichText::new(desc).size(12.0).color(DIM));
        });
    });
    ui.add_space(7.0);
}
fn primary_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add_sized(
        [150.0, 40.0],
        egui::Button::new(
            egui::RichText::new(label)
                .size(14.0)
                .strong()
                .color(egui::Color32::WHITE),
        )
        .fill(egui::Color32::from_rgb(2, 132, 199))
        .corner_radius(10.0),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}
fn ghost_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add_sized(
        [110.0, 40.0],
        egui::Button::new(egui::RichText::new(label).size(14.0).color(DIM))
            .fill(egui::Color32::TRANSPARENT)
            .corner_radius(10.0),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_work(ctx);
        // Sidebar: brand + step list.
        egui::SidePanel::left("setup-sidebar")
            .exact_width(196.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ctx, |ui| {
                if let Some(icon) = &self.icon {
                    ui.image((icon.id(), egui::vec2(64.0, 64.0)));
                    ui.add_space(10.0);
                }
                ui.label(
                    egui::RichText::new("Tiny Notch")
                        .size(20.0)
                        .strong()
                        .color(egui::Color32::WHITE),
                );
                ui.label(
                    egui::RichText::new(format!("Version {VERSION}"))
                        .size(11.5)
                        .color(egui::Color32::from_rgb(148, 163, 184)),
                );
                ui.add_space(26.0);
                for (label, step) in self.steps() {
                    let active = *step == self.step;
                    ui.horizontal(|ui| {
                        let dot = if active {
                            ACCENT
                        } else {
                            egui::Color32::from_rgb(71, 85, 105)
                        };
                        ui.label(egui::RichText::new("●").size(8.0).color(dot));
                        ui.label(egui::RichText::new(*label).size(13.0).strong().color(
                            if active {
                                egui::Color32::WHITE
                            } else {
                                egui::Color32::from_rgb(148, 163, 184)
                            },
                        ));
                    });
                    ui.add_space(10.0);
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.label(
                        egui::RichText::new("Free and open source\nMIT License")
                            .size(11.0)
                            .color(egui::Color32::from_rgb(100, 116, 139)),
                    );
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(248, 250, 252))
                    .inner_margin(egui::Margin::same(28)),
            )
            .show(ctx, |ui| {
                let content_h = ui.available_height() - 56.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), content_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| match self.step {
                        Step::Welcome => {
                            if self.uninstall_mode {
                                heading(ui, "Uninstall Tiny Notch");
                                body(ui, "This removes Tiny Notch from your PC: the program, its Start Menu shortcut, its entry in Windows Settings > Apps, and its settings.");
                                body(ui, "Your files are not touched. Anything you dropped into the Shelf was only a temporary copy and is removed with the settings.");
                            } else {
                                heading(ui, "Welcome to Tiny Notch");
                                body(ui, "Tiny Notch is a small, customizable notch that lives at the top of your Windows screen. Hover it and it springs open with your music, notifications, devices and tools — move away and it shrinks back to a tiny pill with the clock.");
                                body(ui, "It was made because Windows spreads these things across the taskbar, Action Center, Bluetooth settings and a dozen apps. Tiny Notch puts them in one light place that is always one hover away, runs quietly in the background, and uses very little memory.");
                                body(ui, "Setup takes under a minute and needs no admin rights.");
                            }
                        }
                        Step::Features => {
                            heading(ui, "Everything in one hover");
                            feature_row(ui, "Music", "Control whatever is playing — YouTube, Spotify, any app — with cover art, seek bar and animated beats.");
                            feature_row(ui, "Notifications", "Windows notifications with real app icons; click one to open its app, dismiss syncs with Action Center.");
                            feature_row(ui, "Devices, Pen, Shelf, Apps", "Bluetooth battery levels, draw on your screen, a drag-and-drop file shelf, and one-click program shortcuts.");
                            feature_row(ui, "Timer, Water, HUDs", "Pomodoro and stopwatch, drink-water reminders, volume / brightness / caps-lock popups.");
                            feature_row(ui, "Yours to customize", "Six styles, accent colors, your own idle GIF, choose which pages show and how big the notch is.");
                        }
                        Step::Options => {
                            heading(ui, "Install options");
                            body(ui, &format!("Tiny Notch will be installed to:\n{}", install_dir().display()));
                            ui.add_space(4.0);
                            ui.checkbox(&mut self.start_with_windows, "Start Tiny Notch with Windows")
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            ui.add_space(6.0);
                            ui.checkbox(&mut self.start_menu_shortcut, "Create a Start Menu shortcut")
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            ui.add_space(6.0);
                            ui.checkbox(&mut self.launch_after, "Launch Tiny Notch when setup finishes")
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            ui.add_space(14.0);
                            body(ui, "It installs only for your user account, registers in Windows Settings > Apps for clean uninstall, and keeps settings in your AppData folder. No admin rights, no background services, no network access.");
                        }
                        Step::Installing => {
                            heading(ui, if self.uninstall_mode { "Removing Tiny Notch…" } else { "Installing Tiny Notch…" });
                            ui.add_space(10.0);
                            ui.add(
                                egui::ProgressBar::new(self.progress)
                                    .desired_width(ui.available_width())
                                    .corner_radius(8.0)
                                    .fill(ACCENT),
                            );
                            ui.add_space(10.0);
                            body(ui, &self.progress_label.clone());
                        }
                        Step::Finish => {
                            if let Some(err) = &self.error {
                                heading(ui, "Something went wrong");
                                body(ui, err);
                                body(ui, "Nothing was half-installed on purpose: try again, and if it keeps failing, run the portable tiny-notch.exe instead — it needs no installation.");
                            } else if self.uninstall_mode {
                                heading(ui, "Tiny Notch removed");
                                body(ui, &self.status.clone());
                            } else {
                                heading(ui, "You're all set");
                                body(ui, &self.status.clone());
                                body(ui, "Hover the pill at the top-center of your screen to open it. Right-click it to hide it away, and use the tray icon for Settings or Quit. To uninstall later, use Windows Settings > Apps > Tiny Notch.");
                            }
                        }
                    },
                );

                // Footer navigation.
                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    match self.step {
                        Step::Welcome => {
                            if ghost_button(ui, "Cancel") {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if self.uninstall_mode {
                                    if primary_button(ui, "Uninstall") {
                                        self.start_work();
                                    }
                                } else if primary_button(ui, "Next") {
                                    self.step = Step::Features;
                                }
                            });
                        }
                        Step::Features => {
                            if ghost_button(ui, "Back") {
                                self.step = Step::Welcome;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if primary_button(ui, "Next") {
                                    self.step = Step::Options;
                                }
                            });
                        }
                        Step::Options => {
                            if ghost_button(ui, "Back") {
                                self.step = Step::Features;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if primary_button(ui, "Install") {
                                    self.start_work();
                                }
                            });
                        }
                        Step::Installing => {
                            ui.label(egui::RichText::new("Please wait…").size(13.0).color(DIM));
                        }
                        Step::Finish => {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if primary_button(ui, "Finish") {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        }
                    }
                });
            });
    }
}

fn install_with_progress(
    start_with_windows: bool,
    start_menu_shortcut: bool,
    launch_after: bool,
    report: &mut dyn FnMut(f32, &str),
) -> Result<String, String> {
    if APP_EXE.is_empty() {
        return Err("installer was built without the app embedded".into());
    }
    report(0.08, "Preparing install folder…");
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    report(0.22, "Closing any running copy…");
    kill_running();
    report(0.42, "Copying Tiny Notch…");
    let exe = dir.join("tiny-notch.exe");
    std::fs::write(&exe, APP_EXE).map_err(|e| e.to_string())?;
    // Uninstaller = a copy of this setup binary.
    if let Ok(self_exe) = std::env::current_exe() {
        let _ = std::fs::copy(&self_exe, dir.join("uninstall.exe"));
    }
    if start_menu_shortcut {
        report(0.62, "Creating Start Menu shortcut…");
        create_shortcut(&exe)?;
    }
    report(0.76, "Registering with Windows…");
    register_uninstall_entry(&dir)?;
    cleanup_old_install();
    report(0.88, "Applying your options…");
    set_run_key(start_with_windows, &exe);
    if launch_after {
        report(0.96, "Launching Tiny Notch…");
        let _ = std::process::Command::new(&exe).spawn();
    }
    report(1.0, "Done");
    Ok("Tiny Notch is installed and lives in your system tray.".into())
}

fn uninstall() -> Result<String, String> {
    kill_running();
    let _ = std::fs::remove_file(shortcut_path());
    unregister_uninstall_entry();
    set_run_key(false, &install_dir().join("tiny-notch.exe"));
    let _ = std::fs::remove_dir_all(config_dir());
    let _ = std::fs::remove_dir_all(old_config_dir());
    cleanup_old_install();
    let dir = install_dir();
    let _ = std::fs::remove_file(dir.join("tiny-notch.exe"));
    // Self-delete the uninstaller + folder after we exit.
    schedule_self_delete(&dir);
    Ok("Uninstalled. Thanks for trying Tiny Notch.".into())
}

fn kill_running() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        for image in ["tiny-notch.exe", "tony-notch.exe"] {
            let _ = std::process::Command::new("taskkill")
                .args(["/IM", image, "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}

fn schedule_self_delete(dir: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let self_exe = std::env::current_exe().unwrap_or_else(|_| dir.join("uninstall.exe"));
        let script = format!(
            "ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{}\"",
            self_exe.display(),
            dir.display()
        );
        let _ = std::process::Command::new("cmd")
            .args(["/C", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = dir;
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_shortcut(target: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        use windows::core::*;
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        link.SetPath(PCWSTR(wide(&target.to_string_lossy()).as_ptr()))
            .map_err(|e| e.to_string())?;
        if let Some(parent) = target.parent() {
            let _ = link.SetWorkingDirectory(PCWSTR(wide(&parent.to_string_lossy()).as_ptr()));
        }
        let _ = link.SetDescription(w!("Tiny Notch"));
        // Shortcut shows the app icon embedded in the exe.
        let _ = link.SetIconLocation(PCWSTR(wide(&target.to_string_lossy()).as_ptr()), 0);
        let persist: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        let path = shortcut_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        persist
            .Save(PCWSTR(wide(&path.to_string_lossy()).as_ptr()), true)
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = target;
    Ok(())
}

#[cfg(windows)]
fn reg_set_string(key: windows::Win32::System::Registry::HKEY, name: &str, value: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::*;
    let v = wide(value);
    let bytes = unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2) };
    unsafe {
        let _ = RegSetValueExW(key, PCWSTR(wide(name).as_ptr()), None, REG_SZ, Some(bytes));
    }
}

fn register_uninstall_entry(dir: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::System::Registry::*;
        let mut key = HKEY::default();
        let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TinyNotch");
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            path,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()
        .map_err(|e| e.to_string())?;
        reg_set_string(key, "DisplayName", "Tiny Notch");
        reg_set_string(key, "DisplayVersion", VERSION);
        reg_set_string(key, "Publisher", "Mohamed Fetoh");
        reg_set_string(key, "InstallLocation", &dir.to_string_lossy());
        reg_set_string(
            key,
            "UninstallString",
            &format!("\"{}\"", dir.join("uninstall.exe").display()),
        );
        reg_set_string(
            key,
            "DisplayIcon",
            &format!("{},0", dir.join("tiny-notch.exe").to_string_lossy()),
        );
        let size_kb = (APP_EXE.len() / 1024) as u32;
        let _ = RegSetValueExW(
            key,
            w!("EstimatedSize"),
            None,
            REG_DWORD,
            Some(&size_kb.to_le_bytes()),
        );
        for name in ["NoModify", "NoRepair"] {
            let one = 1u32;
            let _ = RegSetValueExW(
                key,
                windows::core::PCWSTR(wide(name).as_ptr()),
                None,
                REG_DWORD,
                Some(&one.to_le_bytes()),
            );
        }
        let _ = RegCloseKey(key);
    }
    #[cfg(not(windows))]
    let _ = dir;
    Ok(())
}

fn unregister_uninstall_entry() {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::System::Registry::*;
        let _ = RegDeleteTreeW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TinyNotch"),
        );
    }
}

fn set_run_key(enable: bool, exe: &std::path::Path) {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::System::Registry::*;
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            None,
            KEY_SET_VALUE,
            &mut key,
        )
        .is_ok()
        {
            let _ = RegDeleteValueW(key, w!("TonyNotch"));
            if enable {
                reg_set_string(key, "TinyNotch", &format!("\"{}\"", exe.display()));
            } else {
                let _ = RegDeleteValueW(key, w!("TinyNotch"));
            }
            let _ = RegCloseKey(key);
        }
    }
    #[cfg(not(windows))]
    let _ = (enable, exe);
}

fn app_icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../../assets/icon/icon-64.png"))
        .expect("embedded app icon")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let exe_name = std::env::current_exe()
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let uninstall_mode = exe_name.contains("uninstall") || args.iter().any(|a| a == "--uninstall");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(if uninstall_mode {
                "Uninstall Tiny Notch"
            } else {
                "Install Tiny Notch"
            })
            .with_inner_size([680.0, 480.0])
            .with_resizable(false)
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Tiny Notch Setup",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            cc.egui_ctx.all_styles_mut(|style| {
                style.interaction.selectable_labels = false;
                style.interaction.multi_widget_text_select = false;
            });
            Ok(Box::new(SetupApp::new(uninstall_mode, &cc.egui_ctx)))
        }),
    )
}

fn install_fonts(ctx: &egui::Context) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let regular = std::fs::read(format!(r"{windir}\Fonts\SegUIVar.ttf"))
        .or_else(|_| std::fs::read(format!(r"{windir}\Fonts\segoeui.ttf")));
    if let Ok(bytes) = regular {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "segoe-ui".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, "segoe-ui".to_owned());
        }
        ctx.set_fonts(fonts);
    }
}
