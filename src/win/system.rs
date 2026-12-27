//! System peeks poll: volume, brightness, locks, keyboard layout, power, mic.
#![allow(unused_imports)]
#[cfg(windows)]
use super::common::*;
use crate::state::*;
use std::sync::mpsc::{Receiver, Sender};
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use windows::core::*;
#[cfg(windows)]
use windows::Win32::Foundation::*;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::*;

// ---------- System peeks: volume / brightness / locks / layout / battery / mic ----------
// Disabled-page gates (audit R-4): app.rs mirrors the config
// here so polling whose only consumer is a disabled page
// stops. Volume peek is gated by the Music page and battery
// peek by Devices + its own toggle (see peek_allowed in
// app.rs). Brightness/caps/num/layout/mic have no page and
// keep their own toggles, so they always poll. When a gate
// is off the last-seen value is reset, so re-enabling primes
// silently instead of firing a stale-change peek.
use std::sync::atomic::{AtomicBool, Ordering};
static VOLUME_GATE: AtomicBool = AtomicBool::new(true);
static BATTERY_GATE: AtomicBool = AtomicBool::new(true);

pub fn set_system_gates(volume: bool, battery: bool) {
    VOLUME_GATE.store(volume, Ordering::Relaxed);
    BATTERY_GATE.store(battery, Ordering::Relaxed);
}

pub fn spawn_system(tx: Sender<SysEvent>) {
    std::thread::spawn(move || {
        use windows::Win32::System::Com::*;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut volume = Volume::new();
        let mut last_vol: Option<(f32, bool)> = None;
        let mut last_bright: Option<f32> = None;
        let mut last_caps: Option<bool> = None;
        let mut last_num: Option<bool> = None;
        let mut last_layout: Option<String> = None;
        let mut last_power: Option<(bool, Option<u8>)> = None; // (ac online, %)
        let mut low_warned: u8 = 0; // 0 none, 20, 10
        let mut last_mic: Option<bool> = None;
        let mut tick: u64 = 0;
        loop {
            // v21: 120ms poll so the language HUD feels
            // instant (was 300ms = visible lag on switch).
            std::thread::sleep(Duration::from_millis(120));
            tick += 1;

            if VOLUME_GATE.load(Ordering::Relaxed) {
                if let Some(v) = volume.as_mut().and_then(|v| v.read()) {
                    if let Some(prev) = last_vol {
                        if (prev.0 - v.0).abs() > 0.001 || prev.1 != v.1 {
                            let _ = tx.send(SysEvent::Volume {
                                level: v.0,
                                muted: v.1,
                            });
                        }
                    }
                    last_vol = Some(v);
                }
            } else {
                last_vol = None;
            }

            // Brightness via Dxva2 every ~1s; absent on many desktops.
            if tick % 8 == 0 {
                if let Some(b) = read_brightness() {
                    if let Some(prev) = last_bright {
                        if (prev - b).abs() > 0.001 {
                            let _ = tx.send(SysEvent::Brightness { level: b });
                        }
                    }
                    last_bright = Some(b);
                }
            }

            let caps = key_toggled(0x14); // VK_CAPITAL
            if let Some(prev) = last_caps {
                if prev != caps {
                    let _ = tx.send(SysEvent::CapsLock(caps));
                }
            }
            last_caps = Some(caps);

            let num = key_toggled(0x90); // VK_NUMLOCK
            if let Some(prev) = last_num {
                if prev != num {
                    let _ = tx.send(SysEvent::NumLock(num));
                }
            }
            last_num = Some(num);

            if let Some(layout) = foreground_layout() {
                if let Some(prev) = &last_layout {
                    if *prev != layout {
                        let _ = tx.send(SysEvent::Layout(layout.clone()));
                    }
                }
                last_layout = Some(layout);
            }

            // Battery + mic every ~2.2s.
            if tick % 18 == 0 {
                if !BATTERY_GATE.load(Ordering::Relaxed) {
                    last_power = None;
                    low_warned = 0;
                } else if let Some((ac, pct)) = read_power() {
                    let mut fire = false;
                    let mut low = false;
                    if let Some((prev_ac, _)) = last_power {
                        if prev_ac != ac {
                            fire = true;
                        }
                    }
                    if !ac {
                        if let Some(p) = pct {
                            if p <= 10 && low_warned != 10 {
                                low_warned = 10;
                                fire = true;
                                low = true;
                            } else if p <= 20 && low_warned == 0 {
                                low_warned = 20;
                                fire = true;
                                low = true;
                            }
                        }
                    } else {
                        low_warned = 0;
                    }
                    if fire {
                        let _ = tx.send(SysEvent::Battery {
                            percent: pct,
                            charging: ac,
                            low,
                        });
                    }
                    last_power = Some((ac, pct));
                }
                let mic = mic_in_use();
                if let Some(prev) = last_mic {
                    if prev != mic {
                        let _ = tx.send(SysEvent::MicInUse(mic));
                    }
                }
                last_mic = Some(mic);
            }
        }
    });
}

fn key_toggled(vk: i32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    unsafe { (GetKeyState(vk) & 1) != 0 }
}

fn foreground_layout() -> Option<String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if tid == 0 {
            return None;
        }
        // Our own window taking foreground (hover/click on
        // the notch) is not a language switch.
        if pid == std::process::id() {
            return None;
        }
        let hkl = GetKeyboardLayout(tid);
        let lang = (hkl.0 as usize & 0xffff) as u16;
        // v21: zero/unknown LANGID (transient during a
        // switch) -> None. The old hex fallback flashed
        // "0000" and recorded a false switch; None keeps
        // the last known layout and shows no peek.
        layout_label(lang).map(|s| s.to_string())
    }
}

fn read_power() -> Option<(bool, Option<u8>)> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    if s.BatteryFlag == 128 {
        return None; // no system battery (desktop)
    }
    let ac = s.ACLineStatus == 1;
    let pct = if s.BatteryLifePercent <= 100 {
        Some(s.BatteryLifePercent)
    } else {
        None
    };
    Some((ac, pct))
}

fn mic_in_use() -> bool {
    use windows::Win32::System::Registry::*;
    // CapabilityAccessManager consent store: an app with
    // LastUsedTimeStart > 0 and LastUsedTimeStop == 0 is using the mic now.
    unsafe fn check_key(key: HKEY, depth: u32) -> bool {
        if depth > 3 {
            return false;
        }
        {
            let name = "LastUsedTimeStop";
            let mut ty = REG_VALUE_TYPE::default();
            let mut data = [0u8; 8];
            let mut len = 8u32;
            let wname: Vec<u16> = name.encode_utf16().chain([0]).collect();
            if RegQueryValueExW(
                key,
                PCWSTR(wname.as_ptr()),
                None,
                Some(&mut ty),
                Some(data.as_mut_ptr()),
                Some(&mut len),
            )
            .is_ok()
            {
                let stop = u64::from_le_bytes(data);
                let start_name: Vec<u16> = "LastUsedTimeStart".encode_utf16().chain([0]).collect();
                let mut sdata = [0u8; 8];
                let mut slen = 8u32;
                if RegQueryValueExW(
                    key,
                    PCWSTR(start_name.as_ptr()),
                    None,
                    None,
                    Some(sdata.as_mut_ptr()),
                    Some(&mut slen),
                )
                .is_ok()
                {
                    let start = u64::from_le_bytes(sdata);
                    if start > 0 && stop == 0 {
                        return true;
                    }
                }
            }
        }
        let mut i = 0u32;
        loop {
            let mut name = [0u16; 256];
            let mut nlen = 256u32;
            if RegEnumKeyExW(
                key,
                i,
                Some(PWSTR(name.as_mut_ptr())),
                &mut nlen,
                None,
                None,
                None,
                None,
            )
            .is_err()
            {
                break;
            }
            let mut sub = HKEY::default();
            if RegOpenKeyExW(key, PCWSTR(name.as_ptr()), None, KEY_READ, &mut sub).is_ok() {
                let found = check_key(sub, depth + 1);
                let _ = RegCloseKey(sub);
                if found {
                    return true;
                }
            }
            i += 1;
        }
        false
    }
    unsafe {
        let mut key = HKEY::default();
        let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone");
        if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut key).is_err() {
            return false;
        }
        let found = check_key(key, 0);
        let _ = RegCloseKey(key);
        found
    }
}

struct Volume {
    endpoint: windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume,
}
impl Volume {
    fn new() -> Option<Self> {
        use windows::Win32::Media::Audio::*;
        use windows::Win32::System::Com::*;
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()?;
            let endpoint = device
                .Activate::<Endpoints::IAudioEndpointVolume>(CLSCTX_ALL, None)
                .ok()?;
            Some(Self { endpoint })
        }
    }
    fn read(&mut self) -> Option<(f32, bool)> {
        unsafe {
            let level = self.endpoint.GetMasterVolumeLevelScalar().ok()?;
            let muted = self.endpoint.GetMute().ok()?.as_bool();
            Some((level, muted))
        }
    }
}

fn read_brightness() -> Option<f32> {
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Graphics::Gdi::*;
    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let out = &mut *(data.0 as *mut Option<f32>);
        if out.is_some() {
            return BOOL(0);
        }
        let mut count = 0u32;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
            return BOOL(1);
        }
        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, &mut monitors).is_ok() {
            for m in &monitors {
                let (mut min, mut cur, mut max) = (0u32, 0u32, 0u32);
                if GetMonitorBrightness(m.hPhysicalMonitor, &mut min, &mut cur, &mut max) != 0
                    && max > min
                {
                    *out = Some((cur - min) as f32 / (max - min) as f32);
                    break;
                }
            }
            let _ = DestroyPhysicalMonitors(&monitors);
        }
        BOOL(1)
    }
    let mut result: Option<f32> = None;
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_proc),
            LPARAM(&mut result as *mut _ as isize),
        );
    }
    result
}
