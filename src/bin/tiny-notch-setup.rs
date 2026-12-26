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
        .join("Microsoft").join("Windows").join("Start Menu")
        .join("Programs").join("Tony Notch.lnk")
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
            None, KEY_SET_VALUE, &mut key,
        ).is_ok() {
            let _ = RegDeleteValueW(key, w!("TonyNotch"));
            let _ = RegCloseKey(key);
        }
    }
}

struct SetupApp {
    uninstall_mode: bool,
    start_with_windows: bool,
    launch_after: bool,
    status: String,
    done: bool,
}

impl SetupApp {
    fn new(uninstall_mode: bool) -> Self {
        Self {
            uninstall_mode,
            start_with_windows: true,
            launch_after: true,
            status: String::new(),
            done: false,
        }
    }
    fn run(&mut self) {
        let result = if self.uninstall_mode {
            uninstall()
        } else {
            install(self.start_with_windows, self.launch_after)
        };
        match result {
            Ok(msg) => {
                self.status = msg;
                self.done = true;
            }
            Err(e) => self.status = format!("Failed: {e}"),
        }
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(18.0);
                ui.label(egui::RichText::new("Tiny Notch").size(26.0).strong());
                ui.label(
                    egui::RichText::new(format!("Version {VERSION}"))
                        .size(12.0)
                        .weak(),
                );
                ui.add_space(14.0);
                if self.uninstall_mode {
                    ui.label("This removes Tiny Notch, its shortcut,");
                    ui.label("settings, and its Windows Apps entry.");
                } else {
                    ui.label(format!("Installs to {}", install_dir().display()));
                    ui.label("No admin rights needed.");
                    ui.add_space(10.0);
                    ui.checkbox(&mut self.start_with_windows, "Start with Windows").on_hover_cursor(egui::CursorIcon::PointingHand);
                    ui.checkbox(&mut self.launch_after, "Launch Tiny Notch after install").on_hover_cursor(egui::CursorIcon::PointingHand);
                }
                ui.add_space(16.0);
                if !self.done {
                    let label = if self.uninstall_mode {
                        "Uninstall"
                    } else {
                        "Install"
                    };
                    if ui
                        .add_sized(
                            [180.0, 42.0],
                            egui::Button::new(egui::RichText::new(label).size(16.0).strong())
                                .corner_radius(12.0),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.run();
                    }
                } else if ui
                    .add_sized(
                        [180.0, 42.0],
                        egui::Button::new(egui::RichText::new("Close").size(16.0))
                            .corner_radius(12.0),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if !self.status.is_empty() {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new(&self.status).size(13.0));
                }
            });
        });
    }
}

fn install(start_with_windows: bool, launch_after: bool) -> Result<String, String> {
    if APP_EXE.is_empty() {
        return Err("installer was built without the app embedded".into());
    }
    let dir = install_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    kill_running();
    let exe = dir.join("tiny-notch.exe");
    std::fs::write(&exe, APP_EXE).map_err(|e| e.to_string())?;
    // Uninstaller = a copy of this setup binary.
    if let Ok(self_exe) = std::env::current_exe() {
        let _ = std::fs::copy(&self_exe, dir.join("uninstall.exe"));
    }
    create_shortcut(&exe)?;
    register_uninstall_entry(&dir)?;
    cleanup_old_install();
    set_run_key(start_with_windows, &exe);
    if launch_after {
        let _ = std::process::Command::new(&exe).spawn();
    }
    Ok("Installed. Tiny Notch lives in your system tray;\nhover the notch at the top of the screen.".into())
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

fn schedule_self_delete(dir: &PathBuf) {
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

fn create_shortcut(target: &PathBuf) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        use windows::core::*;
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::*;
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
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
        let _ = RegSetValueExW(
            key,
            PCWSTR(wide(name).as_ptr()),
            None,
            REG_SZ,
            Some(bytes),
        );
    }
}

fn register_uninstall_entry(dir: &PathBuf) -> Result<(), String> {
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

fn set_run_key(enable: bool, exe: &PathBuf) {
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
    let uninstall_mode =
        exe_name.contains("uninstall") || args.iter().any(|a| a == "--uninstall");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(if uninstall_mode {
                "Uninstall Tiny Notch"
            } else {
                "Install Tiny Notch"
            })
            .with_inner_size([420.0, 340.0])
            .with_resizable(false)
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Tiny Notch Setup",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.all_styles_mut(|style| {
                style.interaction.selectable_labels = false;
                style.interaction.multi_widget_text_select = false;
            });
            Ok(Box::new(SetupApp::new(uninstall_mode)))
        }),
    )
}
