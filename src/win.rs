//! Windows integration. Real implementation on Windows, inert stubs elsewhere
//! (so `cargo check` on Linux still works).
use crate::state::*;
use std::sync::mpsc::{Receiver, Sender};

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

#[cfg(windows)]
mod imp {
    use super::*;
    use std::time::Duration;
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub fn screen_width() -> i32 {
        unsafe { GetSystemMetrics(SM_CXSCREEN) }
    }
    pub fn screen_height() -> i32 {
        unsafe { GetSystemMetrics(SM_CYSCREEN) }
    }

    pub fn beep() {
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_OK);
        }
    }

    pub fn already_running() -> bool {
        use windows::Win32::System::Threading::CreateMutexW;
        unsafe {
            match CreateMutexW(None, false, w!("Local\\TinyNotchSingleInstance")) {
                Ok(_h) => GetLastError() == ERROR_ALREADY_EXISTS,
                Err(_) => false,
            }
        }
    }

    /// Background-only: no taskbar button, no Alt-Tab. Window starts
    /// hidden, style applied before first show, re-checked every frame.
    pub fn hide_from_taskbar(hwnd_raw: isize) -> bool {
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            if hwnd.0.is_null() {
                return false;
            }
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let want = (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
            if want != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want);
                if IsWindowVisible(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    let _ = ShowWindow(hwnd, SW_SHOWNA);
                }
                delete_taskbar_tab(hwnd);
                let now = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                return now & WS_EX_TOOLWINDOW.0 as isize != 0
                    && now & WS_EX_APPWINDOW.0 as isize == 0;
            }
            true
        }
    }

    unsafe fn delete_taskbar_tab(hwnd: HWND) {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Ok(list) =
            CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        {
            let _ = list.HrInit();
            let _ = list.DeleteTab(hwnd);
        }
    }

    pub fn dpi_scale() -> f32 {
        use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX};
        unsafe {
            let dc = GetDC(None);
            let dpi = GetDeviceCaps(Some(dc), LOGPIXELSX) as f32;
            let _ = ReleaseDC(None, dc);
            if dpi > 0.0 {
                (dpi / 96.0).clamp(1.0, 3.0)
            } else {
                1.0
            }
        }
    }

    // Fixed-window click-through: WS_EX_LAYERED|WS_EX_TRANSPARENT
    // toggled by cursor poll + pill-shaped window region.
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
    static PILL_L: AtomicI32 = AtomicI32::new(0);
    static PILL_T: AtomicI32 = AtomicI32::new(0);
    static PILL_R: AtomicI32 = AtomicI32::new(0);
    static PILL_B: AtomicI32 = AtomicI32::new(0);
    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static HIT_TEST_INSTALLED: AtomicBool = AtomicBool::new(false);
    static CLICK_THROUGH: AtomicI32 = AtomicI32::new(-1);
    static REGION_KEY: AtomicIsize = AtomicIsize::new(0);

    pub fn set_pill_hit_rect(l: i32, t: i32, r: i32, b: i32) {
        PILL_L.store(l, Ordering::Relaxed);
        PILL_T.store(t, Ordering::Relaxed);
        PILL_R.store(r, Ordering::Relaxed);
        PILL_B.store(b, Ordering::Relaxed);
    }

    pub fn update_click_through(
        hwnd_raw: isize,
        inside: bool,
        l: i32,
        t: i32,
        r: i32,
        b: i32,
        radius: i32,
        shoulder: i32,
    ) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            let want_through = if inside { 0 } else { 1 };
            if CLICK_THROUGH.load(Ordering::Relaxed) != want_through {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let mut new_ex = ex | WS_EX_LAYERED.0 as isize;
                if inside {
                    new_ex &= !(WS_EX_TRANSPARENT.0 as isize);
                } else {
                    new_ex |= WS_EX_TRANSPARENT.0 as isize;
                }
                if new_ex != ex {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
                }
                CLICK_THROUGH.store(want_through, Ordering::Relaxed);
            }
            let key = ((l as isize) << 48)
                ^ ((t.max(0) as isize) << 36)
                ^ ((r as isize) << 24)
                ^ ((b as isize) << 12)
                ^ ((radius as isize) << 6)
                ^ (shoulder as isize);
            if REGION_KEY.load(Ordering::Relaxed) != key && r > l && b > t.max(0) {
                use windows::Win32::Graphics::Gdi::*;
                // Region is aliased by nature: outset it 2px beyond
                // the pill so the painter's anti-aliased fringe
                // shows instead of stair-stepping at the region
                // edge (pixelated corners/shoulders). Clicks in
                // that 2px fringe still pass through whenever the
                // cursor is outside the pill, via the
                // WS_EX_TRANSPARENT toggle above.
                let (l, r, b, radius, shoulder) = (l - 2, r + 2, b + 2, radius + 2, shoulder + 2);
                let top = t.max(0);
                let rad = radius.clamp(0, ((b - top) / 2).max(0));
                let body = CreateRoundRectRgn(l, top, r + 1, b + 1, rad * 2, rad * 2);
                if !body.0.is_null() {
                    if rad > 0 {
                        let strip = CreateRectRgn(l, top, r + 1, top + rad + 1);
                        if !strip.0.is_null() {
                            CombineRgn(Some(body), Some(body), Some(strip), RGN_OR);
                            let _ = DeleteObject(strip.into());
                        }
                    }
                    let s = shoulder.max(0);
                    if s > 0 && t >= 0 {
                        for side in [-1i32, 1] {
                            let cx = if side < 0 { l } else { r };
                            let mut pts: Vec<POINT> = Vec::new();
                            pts.push(POINT { x: cx, y: top });
                            pts.push(POINT {
                                x: cx + side * s,
                                y: top,
                            });
                            for i in 0..=24 {
                                let tt = i as f32 / 24.0;
                                let ang = tt * std::f32::consts::FRAC_PI_2;
                                pts.push(POINT {
                                    x: cx
                                        + (side as f32 * s as f32 * (1.0 - ang.sin())).round()
                                            as i32,
                                    y: top + (s as f32 * (1.0 - ang.cos())).round() as i32,
                                });
                            }
                            pts.push(POINT { x: cx, y: top + s });
                            let poly = CreatePolygonRgn(&pts, WINDING);
                            if !poly.0.is_null() {
                                CombineRgn(Some(body), Some(body), Some(poly), RGN_OR);
                                let _ = DeleteObject(poly.into());
                            }
                        }
                    }
                    if SetWindowRgn(hwnd, Some(body), false) == 0 {
                        let _ = DeleteObject(body.into());
                    } else {
                        REGION_KEY.store(key, Ordering::Relaxed);
                    }
                }
            }
        }
    }

    pub fn install_hit_test(hwnd_raw: isize) {
        if HIT_TEST_INSTALLED.swap(true, Ordering::SeqCst) {
            return;
        }
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            if hwnd.0.is_null() {
                HIT_TEST_INSTALLED.store(false, Ordering::SeqCst);
                return;
            }
            let orig = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, notch_wndproc as *const () as isize);
            if orig == 0 {
                HIT_TEST_INSTALLED.store(false, Ordering::SeqCst);
            } else {
                ORIG_WNDPROC.store(orig, Ordering::SeqCst);
            }
        }
    }

    unsafe extern "system" fn notch_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_MOUSEACTIVATE {
            return LRESULT(3); // MA_NOACTIVATE: never steal focus
        }
        let orig = ORIG_WNDPROC.load(Ordering::SeqCst);
        if orig != 0 {
            let proc: WNDPROC = std::mem::transmute(orig);
            CallWindowProcW(proc, hwnd, msg, wparam, lparam)
        } else {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }

    /// Real Windows acrylic backdrop for the Acrylic style
    /// (v15 revision). Two routes, both dynamically loaded so
    /// older Windows simply no-ops:
    /// 1. Win11: DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE
    ///    =38, DWMSBT_TRANSIENTWINDOW=3 acrylic / DWMSBT_NONE=1).
    /// 2. Win10 fallback: SetWindowCompositionAttribute with
    ///    ACCENT_ENABLE_ACRYLICBLURBEHIND + dark tint; disabled
    ///    via ACCENT_DISABLED.
    /// Cached: only touches DWM when the style actually flips.
    /// The pill fill is translucent in this style, and the
    /// pill-shaped window region clips the backdrop to the pill.
    pub fn set_acrylic(hwnd_raw: isize, enabled: bool) {
        use std::sync::atomic::{AtomicI32, Ordering};
        static STATE: AtomicI32 = AtomicI32::new(-1);
        let want = if enabled { 1 } else { 0 };
        if hwnd_raw == 0 || STATE.load(Ordering::Relaxed) == want {
            return;
        }
        STATE.store(want, Ordering::Relaxed);
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            // Route 1: DWM system backdrop (Windows 11 22H2+).
            if let Ok(dwm) = LoadLibraryW(w!("dwmapi.dll")) {
                if let Some(proc) = GetProcAddress(dwm, windows::core::s!("DwmSetWindowAttribute"))
                {
                    type DwmSet =
                        unsafe extern "system" fn(HWND, u32, *const core::ffi::c_void, u32) -> i32;
                    let f: DwmSet = std::mem::transmute(proc);
                    let backdrop: i32 = if enabled { 3 } else { 1 }; // TRANSIENTWINDOW : NONE
                    let hr = f(
                        hwnd,
                        38,
                        &backdrop as *const i32 as *const core::ffi::c_void,
                        4,
                    );
                    if hr >= 0 && enabled {
                        return;
                    }
                    if hr >= 0 && !enabled {
                        // Also clear any composition accent below.
                    }
                }
            }
            // Route 2: undocumented composition attribute (Win10+).
            #[repr(C)]
            struct AccentPolicy {
                state: u32,
                flags: u32,
                gradient: u32,
                anim: u32,
            }
            #[repr(C)]
            struct CompAttrData {
                attr: u32,
                data: *mut core::ffi::c_void,
                size: usize,
            }
            if let Ok(user32) = LoadLibraryW(w!("user32.dll")) {
                if let Some(proc) =
                    GetProcAddress(user32, windows::core::s!("SetWindowCompositionAttribute"))
                {
                    type SetComp = unsafe extern "system" fn(HWND, *mut CompAttrData) -> i32;
                    let f: SetComp = std::mem::transmute(proc);
                    let mut policy = AccentPolicy {
                        // 4 = ACCENT_ENABLE_ACRYLICBLURBEHIND, 0 = DISABLED
                        state: if enabled { 4 } else { 0 },
                        flags: 2, // draw all borders
                        // ABGR tint: dark blue-gray, alpha ~0x99
                        gradient: if enabled { 0x99241C14 } else { 0 },
                        anim: 0,
                    };
                    let mut data = CompAttrData {
                        attr: 19, // WCA_ACCENT_POLICY
                        data: &mut policy as *mut AccentPolicy as *mut core::ffi::c_void,
                        size: std::mem::size_of::<AccentPolicy>(),
                    };
                    let _ = f(hwnd, &mut data);
                }
            }
        }
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p).ok()? }
        Some((p.x, p.y))
    }

    pub fn idle_secs() -> u64 {
        use windows::Win32::System::SystemInformation::GetTickCount;
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        unsafe {
            if GetLastInputInfo(&mut info).as_bool() {
                return (GetTickCount().wrapping_sub(info.dwTime) / 1000) as u64;
            }
        }
        0
    }

    /// Clock following Windows time format by default; no AM/PM ever.
    pub fn clock_parts(format: &str) -> String {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let t = unsafe { GetLocalTime() };
        let twelve = match format {
            "12h" => true,
            "24h" => false,
            _ => windows_uses_12h(),
        };
        format_hm(t.wHour, t.wMinute, twelve)
    }

    fn format_hm(hour: u16, minute: u16, twelve: bool) -> String {
        if twelve {
            let h12 = match hour % 12 {
                0 => 12,
                h => h,
            };
            format!("{h12}:{minute:02}")
        } else {
            format!("{hour:02}:{minute:02}")
        }
    }

    fn windows_uses_12h() -> bool {
        if let Some(fmt) = read_international_string("sTimeFormat") {
            if fmt.contains('h') || fmt.contains("tt") {
                return true;
            }
            if fmt.contains('H') {
                return false;
            }
        }
        use windows::Win32::Globalization::GetLocaleInfoEx;
        let mut buf = [0u16; 64];
        let n = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), 0x1003, Some(&mut buf)) };
        if n > 1 {
            let fmt = String::from_utf16_lossy(&buf[..(n - 1) as usize]);
            return fmt.contains('h') || fmt.contains("tt");
        }
        true
    }

    fn read_international_string(name: &str) -> Option<String> {
        use windows::Win32::System::Registry::*;
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!("Control Panel\\International"),
                None,
                KEY_READ,
                &mut key,
            )
            .is_err()
            {
                return None;
            }
            let wname: Vec<u16> = name.encode_utf16().chain([0]).collect();
            let mut buf = [0u16; 128];
            let mut len = (buf.len() * 2) as u32;
            let ok = RegQueryValueExW(
                key,
                PCWSTR(wname.as_ptr()),
                None,
                None,
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut len),
            )
            .is_ok();
            let _ = RegCloseKey(key);
            if !ok {
                return None;
            }
            let chars = (len as usize / 2).min(buf.len());
            let s = String::from_utf16_lossy(&buf[..chars]);
            Some(s.trim_end_matches('\0').to_string())
        }
    }

    pub fn set_start_with_windows(enable: bool) {
        use windows::Win32::System::Registry::*;
        unsafe {
            let mut key = HKEY::default();
            let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
            if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_SET_VALUE, &mut key).is_err() {
                return;
            }
            let name = w!("TinyNotch");
            if enable {
                if let Ok(exe) = std::env::current_exe() {
                    let v: Vec<u16> = exe
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
                    let rc = RegSetValueExW(key, name, None, REG_SZ, Some(bytes));
                    if rc.is_err() {
                        crate::log::warn(&format!(
                            "start-with-windows registry write failed: {rc:?}"
                        ));
                    }
                }
            } else {
                let _ = RegDeleteValueW(key, name);
            }
            let _ = RegCloseKey(key);
        }
    }

    /// WinRT calls on a bare thread need an initialized apartment.
    /// Devices got this in v10 after silent empty results; media
    /// and notifications never did — prime suspect for the v13
    /// notifications death (listener creation / RequestAccessAsync
    /// failing or hanging with no apartment, thread exiting or
    /// blocking before the first poll: no list, no bell, no peek).
    fn ro_init_mta() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(
                windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
            );
        }
    }

    /// v21: every GSMTC session, best first (see
    /// state::session_score). No AUMID dedupe: one app can own
    /// several sessions (browser windows, Electron players like
    /// Anghami) and the playing one is not always the first.
    /// Display, art and commands all use this same order, so
    /// what you see is what the buttons control.
    fn ordered_sessions(
        manager: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager,
    ) -> Vec<windows::Media::Control::GlobalSystemMediaTransportControlsSession> {
        use windows::Media::Control::*;
        let current_id = manager
            .GetCurrentSession()
            .and_then(|s| s.SourceAppUserModelId())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let mut scored: Vec<(i32, usize, GlobalSystemMediaTransportControlsSession)> = Vec::new();
        if let Ok(list) = manager.GetSessions() {
            for (i, sess) in list.into_iter().take(10).enumerate() {
                let status = sess
                    .GetPlaybackInfo()
                    .and_then(|info| info.PlaybackStatus())
                    .ok();
                let playing = status
                    == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
                let paused =
                    status == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused);
                let has_timeline = sess
                    .GetTimelineProperties()
                    .map(|t| {
                        let end = t.EndTime().map(|v| v.Duration).unwrap_or(0);
                        let start = t.StartTime().map(|v| v.Duration).unwrap_or(0);
                        end > start
                    })
                    .unwrap_or(false);
                // Metadata check only when it can change the
                // ranking (playing/paused sessions).
                let has_metadata = if playing || paused {
                    sess.TryGetMediaPropertiesAsync()
                        .and_then(|o| o.get())
                        .map(|props| {
                            !props
                                .Title()
                                .map(|v| v.to_string())
                                .unwrap_or_default()
                                .trim()
                                .is_empty()
                                || !props
                                    .Artist()
                                    .map(|v| v.to_string())
                                    .unwrap_or_default()
                                    .trim()
                                    .is_empty()
                        })
                        .unwrap_or(false)
                } else {
                    false
                };
                let is_current = !current_id.is_empty()
                    && sess
                        .SourceAppUserModelId()
                        .map(|v| v.to_string())
                        .unwrap_or_default()
                        == current_id;
                let score = session_score(playing, paused, has_metadata, has_timeline, is_current);
                scored.push((score, i, sess));
            }
        }
        // Highest score first; original order breaks ties.
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.into_iter().map(|(_, _, sess)| sess).collect()
    }

    // ---------- Media (any app) ----------
    pub fn spawn_media(tx: Sender<MediaState>, rx: Receiver<MediaCmd>) {
        std::thread::spawn(move || {
            ro_init_mta();
            use windows::Media::Control::*;
            let manager = match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .and_then(|op| op.get())
            {
                Ok(m) => m,
                Err(_) => return,
            };
            let snapshot = |manager: &GlobalSystemMediaTransportControlsSessionManager| {
                let mut title = String::new();
                let mut pos = 0.0f64;
                if let Some(s) = ordered_sessions(manager).into_iter().next() {
                    if let Ok(props) = s.TryGetMediaPropertiesAsync().and_then(|o| o.get()) {
                        title = props.Title().map(|v| v.to_string()).unwrap_or_default();
                    }
                    if let Ok(tl) = s.GetTimelineProperties() {
                        let p = tl
                            .Position()
                            .map(|v| v.Duration as f64 / 1e7)
                            .unwrap_or(0.0);
                        let st = tl
                            .StartTime()
                            .map(|v| v.Duration as f64 / 1e7)
                            .unwrap_or(0.0);
                        pos = p - st;
                    }
                }
                (title, pos)
            };
            let changed = |before: &(String, f64), after: &(String, f64)| {
                after.0 != before.0 || after.1 < before.1 - 1.0 || after.1 > before.1 + 2.5
            };
            // v20: generation-token art tracker with a refetch
            // schedule (see state::ArtTracker). The old code
            // fetched art once at the first poll seeing the new
            // title — exactly when Chromium browsers still serve
            // the previous track's thumbnail — and never again.
            let mut art = ArtTracker::default();
            let mut last_thumb: Option<Vec<u8>> = None;
            let clock = std::time::Instant::now();
            loop {
                match rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(cmd) => {
                        // v20: order sessions playing-first (current
                        // session first among equals) so commands
                        // and display target the same session even
                        // when a paused app lingers in the list.
                        let sessions = ordered_sessions(&manager);
                        match cmd {
                            MediaCmd::Next | MediaCmd::Previous => {
                                let before = snapshot(&manager);
                                let mut done = false;
                                for session in &sessions {
                                    let ok = match cmd {
                                        MediaCmd::Next => session
                                            .TrySkipNextAsync()
                                            .and_then(|o| o.get())
                                            .unwrap_or(false),
                                        _ => session
                                            .TrySkipPreviousAsync()
                                            .and_then(|o| o.get())
                                            .unwrap_or(false),
                                    };
                                    if ok {
                                        std::thread::sleep(Duration::from_millis(350));
                                        if changed(&before, &snapshot(&manager)) {
                                            done = true;
                                            break;
                                        }
                                    }
                                }
                                if !done {
                                    send_media_key(match cmd {
                                        MediaCmd::Next => 0xB0,
                                        _ => 0xB1,
                                    });
                                    std::thread::sleep(Duration::from_millis(350));
                                    done = changed(&before, &snapshot(&manager));
                                }
                                if !done {
                                    send_appcommand(match cmd {
                                        MediaCmd::Next => 11,
                                        _ => 12,
                                    });
                                }
                            }
                            MediaCmd::PlayPause | MediaCmd::Seek(_) => {
                                let mut done = false;
                                for session in &sessions {
                                    if done {
                                        break;
                                    }
                                    done = match cmd {
                                        MediaCmd::PlayPause => session
                                            .GetPlaybackInfo()
                                            .and_then(|i| i.PlaybackStatus())
                                            .map(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                                            .and_then(|playing| {
                                                if playing { session.TryPauseAsync()?.get() }
                                                else { session.TryPlayAsync()?.get() }
                                            })
                                            .unwrap_or(false),
                                        MediaCmd::Seek(secs) => {
                                            let start = session.GetTimelineProperties()
                                                .and_then(|t| t.StartTime())
                                                .map(|t| t.Duration).unwrap_or(0);
                                            let mut target = start + (secs * 10_000_000.0) as i64;
                                            if let Ok(tl) = session.GetTimelineProperties() {
                                                if let Ok(min) = tl.MinSeekTime() { target = target.max(min.Duration); }
                                                if let Ok(max) = tl.MaxSeekTime() {
                                                    if max.Duration > 0 { target = target.min(max.Duration); }
                                                }
                                            }
                                            session.TryChangePlaybackPositionAsync(target)
                                                .and_then(|o| o.get()).unwrap_or(false)
                                        }
                                        _ => unreachable!(),
                                    };
                                }
                            }
                        }
                        // v14: fall through to an immediate state
                        // poll. The old `continue` starved state
                        // updates during drag-seek commands, so
                        // the bar/times froze then jumped.
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(_) => {}
                }
                let mut st = MediaState::default();
                // v20 session selection: prefer a PLAYING session
                // (the current one if it is playing); fall back to
                // the current session, then any session. Display,
                // art and controls must all come from this one
                // session — mixing a paused app's session with the
                // playing app's is how title/art can disagree.
                let session = ordered_sessions(&manager).into_iter().next();
                if let Some(session) = session {
                    st.has_session = true;
                    let raw_id = session
                        .SourceAppUserModelId()
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    st.source_app = friendly_app(&raw_id);
                    if let Ok(timeline) = session.GetTimelineProperties() {
                        let pos = timeline
                            .Position()
                            .map(|t| t.Duration as f64 / 1e7)
                            .unwrap_or(0.0);
                        let end = timeline
                            .EndTime()
                            .map(|t| t.Duration as f64 / 1e7)
                            .unwrap_or(0.0);
                        let start = timeline
                            .StartTime()
                            .map(|t| t.Duration as f64 / 1e7)
                            .unwrap_or(0.0);
                        if end > start {
                            st.duration_secs = end - start;
                            st.position_secs = (pos - start).clamp(0.0, st.duration_secs);
                        }
                    }
                    if let Ok(info) = session.GetPlaybackInfo() {
                        st.seek_enabled = info
                            .Controls()
                            .and_then(|c| c.IsPlaybackPositionEnabled())
                            .unwrap_or(false);
                        if let Ok(s) = info.PlaybackStatus() {
                            st.playing = s
                                == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
                        }
                    }
                    if let Ok(props) = session.TryGetMediaPropertiesAsync().and_then(|o| o.get()) {
                        st.title = props.Title().map(|s| s.to_string()).unwrap_or_default();
                        st.artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
                        let album = props
                            .AlbumTitle()
                            .map(|v| v.to_string())
                            .unwrap_or_default();
                        st.album = album.clone();
                        // Raw AUMID in the key (not the friendly
                        // name): two browser profiles/apps that map
                        // to the same friendly name must not share
                        // a track identity.
                        let key = format!("{}|{}|{}|{}", raw_id, st.title, st.artist, album);
                        let now = clock.elapsed().as_secs_f64();
                        if art.observe(&key, now) {
                            last_thumb = None;
                        }
                        if art.fetch_due(now) {
                            let generation = art.generation;
                            art.mark_fetch(now);
                            let fetched = props
                                .Thumbnail()
                                .ok()
                                .and_then(|t| read_thumbnail(&t))
                                .filter(|bytes| image::load_from_memory(bytes).is_ok());
                            if let Some(bytes) = fetched {
                                // Re-read properties AFTER the fetch:
                                // if the track moved on while the
                                // stream was reading, discard.
                                let key_after = session
                                    .TryGetMediaPropertiesAsync()
                                    .and_then(|o| o.get())
                                    .map(|p| {
                                        format!(
                                            "{}|{}|{}|{}",
                                            raw_id,
                                            p.Title().map(|s| s.to_string()).unwrap_or_default(),
                                            p.Artist().map(|s| s.to_string()).unwrap_or_default(),
                                            p.AlbumTitle()
                                                .map(|v| v.to_string())
                                                .unwrap_or_default()
                                        )
                                    })
                                    .unwrap_or_default();
                                if art.accept(generation, &key_after, &bytes).is_some() {
                                    last_thumb = Some(bytes);
                                }
                            }
                        }
                        st.thumbnail_key = art.key.clone();
                        st.thumbnail_generation = art.generation;
                        st.thumbnail_revision = art.revision;
                        st.thumbnail_png = if art.revision != 0 {
                            last_thumb.clone()
                        } else {
                            None
                        };
                    }
                } else {
                    art.clear();
                    last_thumb = None;
                }
                if tx.send(st).is_err() {
                    return;
                }
            }
        });
    }

    fn send_media_key(vk: u16) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
            KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC,
            VIRTUAL_KEY,
        };
        unsafe {
            let scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16;
            let make = |flags: KEYBD_EVENT_FLAGS| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk),
                        wScan: scan,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let inputs = [
                make(KEYEVENTF_EXTENDEDKEY),
                make(KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
            ];
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    fn send_appcommand(command: isize) {
        use windows::core::w;
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetForegroundWindow, PostMessageW, WM_APPCOMMAND,
        };
        unsafe {
            let lparam = LPARAM(command << 16);
            let fg = GetForegroundWindow();
            if !fg.is_invalid() {
                let _ = PostMessageW(Some(fg), WM_APPCOMMAND, WPARAM(fg.0 as usize), lparam);
            }
            if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), None) {
                let _ = PostMessageW(Some(tray), WM_APPCOMMAND, WPARAM(tray.0 as usize), lparam);
            }
        }
    }

    fn friendly_app(id: &str) -> String {
        let lower = id.to_lowercase();
        for (needle, name) in [
            ("chrome", "Chrome"),
            ("msedge", "Edge"),
            ("firefox", "Firefox"),
            ("spotify", "Spotify"),
            ("zen", "Zen"),
            ("brave", "Brave"),
            ("vlc", "VLC"),
        ] {
            if lower.contains(needle) {
                return name.to_string();
            }
        }
        let base = id.split('!').next().unwrap_or(id);
        let base = base.split('_').next().unwrap_or(base);
        base.rsplit('.').next().unwrap_or(base).to_string()
    }

    fn read_thumbnail(
        reference: &windows::Storage::Streams::IRandomAccessStreamReference,
    ) -> Option<Vec<u8>> {
        use windows::Storage::Streams::DataReader;
        // v15 review: these waits were unbounded .get() — a logo
        // stream that never completes would hang the whole
        // notifications thread (no list, no peek, no bell).
        // Hard timeouts, same as every other async wait.
        let stream = wait_async(&reference.OpenReadAsync().ok()?, Duration::from_secs(2)).ok()?;
        let size = stream.Size().ok()? as u32;
        if size == 0 || size > 4_000_000 {
            return None;
        }
        let input = stream.GetInputStreamAt(0).ok()?;
        let reader = DataReader::CreateDataReader(&input).ok()?;
        // v20: LoadAsync may return fewer bytes than requested;
        // keep loading until the whole stream is buffered (or a
        // load makes no progress), then read exactly what is
        // buffered. Reading `size` bytes unconditionally either
        // failed or, worse, could surface a truncated image.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            let buffered = reader.UnconsumedBufferLength().unwrap_or(0);
            if buffered >= size || std::time::Instant::now() >= deadline {
                break;
            }
            let loaded = wait_async(
                &reader.LoadAsync(size - buffered).ok()?,
                Duration::from_millis(700),
            )
            .ok()?;
            if loaded == 0 {
                break;
            }
        }
        let buffered = reader.UnconsumedBufferLength().ok()?;
        if buffered == 0 {
            return None;
        }
        let mut buf = vec![0u8; buffered.min(size) as usize];
        reader.ReadBytes(&mut buf).ok()?;
        Some(buf)
    }

    // ---------- Notifications (v15 REWRITE from scratch) ----------
    // User state: Windows Action Center + popups work, notch
    // showed nothing (no peek, empty page) through v14. Line-by-
    // line audit hypotheses addressed here:
    //  1. Async .get() with NO timeout: if RequestAccessAsync or
    //     GetNotificationsAsync never completes on this thread,
    //     the old thread hung forever and the UI never received
    //     a single state. -> Every async wait now has a timeout
    //     and reports a truthful diagnostic instead of hanging.
    //  2. Apartment: listener events/access prompts behave best
    //     on an STA thread with a message pump. -> STA +
    //     PeekMessage pump between polls.
    //  3. Silent failures: every failure path now sends a state
    //     with access_checked=true and a diagnostic string the
    //     page displays, so "empty" is never unexplained.
    //  4. Poll-only detection could miss/coalesce changes. ->
    //     NotificationChanged event sets a flag for immediate
    //     re-poll, 1.2s poll remains as fallback (two-way sync).
    //  5. One bad toast (logo/binding) must not kill the list:
    //     per-item fallbacks, logo fetch is best-effort.
    pub fn spawn_notifications(tx: Sender<NotifState>, rx: Receiver<NotifCmd>) {
        std::thread::spawn(move || {
            unsafe {
                let _ = windows::Win32::System::WinRT::RoInitialize(
                    windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED,
                );
            }
            use std::sync::atomic::{AtomicBool, Ordering};
            use std::sync::Arc;
            use windows::Foundation::TypedEventHandler;
            use windows::UI::Notifications::Management::*;

            let changed = Arc::new(AtomicBool::new(true));
            let mut logo_cache: std::collections::HashMap<String, Vec<u8>> =
                std::collections::HashMap::new();
            let mut last_items: Vec<NotifItem> = Vec::new();
            let mut listener: Option<UserNotificationListener> = None;
            let mut event_token: Option<i64> = None;
            let mut last_access_request: Option<std::time::Instant> = None;
            let mut diagnostic = String::from("Starting notification listener…");

            loop {
                // STA message pump (access prompt / events).
                pump_messages();
                if listener.is_none() {
                    match UserNotificationListener::Current() {
                        Ok(l) => {
                            // Event-driven immediate re-poll.
                            let flag = changed.clone();
                            let handler = TypedEventHandler::<
                                UserNotificationListener,
                                windows::UI::Notifications::UserNotificationChangedEventArgs,
                            >::new(move |_, _| {
                                flag.store(true, Ordering::Relaxed);
                                Ok(())
                            });
                            event_token = l.NotificationChanged(&handler).ok();
                            listener = Some(l);
                            diagnostic = "Listener created".into();
                        }
                        Err(e) => {
                            diagnostic = format!("Listener unavailable: {e}");
                            let st = NotifState {
                                access_allowed: false,
                                access_checked: true,
                                items: last_items.clone(),
                                diagnostic: diagnostic.clone(),
                            };
                            if tx.send(st).is_err() {
                                return;
                            }
                            match rx.recv_timeout(Duration::from_millis(2000)) {
                                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                                _ => continue,
                            }
                        }
                    }
                }
                // Audit R-3: no unwrap under panic=abort — a
                // missing listener retries next loop instead of
                // killing the whole app.
                let Some(l) = listener.as_ref() else {
                    crate::log::warn("notification listener missing; retrying");
                    match rx.recv_timeout(Duration::from_millis(2000)) {
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                        _ => continue,
                    }
                };
                let access = l.GetAccessStatus().ok();
                let allowed = access == Some(UserNotificationListenerAccessStatus::Allowed);
                if !allowed
                    && last_access_request
                        .map(|t| t.elapsed() >= Duration::from_secs(30))
                        .unwrap_or(true)
                {
                    last_access_request = Some(std::time::Instant::now());
                    if let Ok(op) = l.RequestAccessAsync() {
                        let _ = wait_async(&op, Duration::from_secs(10));
                    }
                    changed.store(true, Ordering::Relaxed);
                }

                if changed.swap(false, Ordering::Relaxed) {
                    if !allowed {
                        // Don't hammer GetNotificationsAsync when
                        // access is off (it errors/times out and
                        // would bury the real diagnostic).
                        diagnostic = format!(
                            "Access: {} — allow notification access in Windows Settings",
                            access_label(access)
                        );
                        last_items.clear();
                    } else {
                        match fetch_notifications(l, &mut logo_cache) {
                            Ok(items) => {
                                diagnostic = format!(
                                    "Access: {} · {} in Action Center",
                                    access_label(l.GetAccessStatus().ok()),
                                    items.len()
                                );
                                last_items = items;
                            }
                            Err(msg) => {
                                diagnostic = msg;
                                // Keep last known list on transient error.
                            }
                        }
                    }
                    let st = NotifState {
                        access_allowed: l.GetAccessStatus().ok()
                            == Some(UserNotificationListenerAccessStatus::Allowed),
                        access_checked: true,
                        items: last_items.clone(),
                        diagnostic: diagnostic.clone(),
                    };
                    if tx.send(st).is_err() {
                        return;
                    }
                }

                // Wait: commands wake us instantly; event flag is
                // checked every 250ms; fallback poll every 1.2s.
                let deadline = std::time::Instant::now() + Duration::from_millis(1200);
                loop {
                    match rx.recv_timeout(Duration::from_millis(250)) {
                        Ok(cmd) => {
                            apply_notif_cmd(l, cmd);
                            changed.store(true, Ordering::Relaxed);
                            break;
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            if let Some(tok) = event_token {
                                let _ = l.RemoveNotificationChanged(tok);
                            }
                            return;
                        }
                        Err(_) => {
                            pump_messages();
                            if changed.load(Ordering::Relaxed)
                                || std::time::Instant::now() >= deadline
                            {
                                changed.store(true, Ordering::Relaxed);
                                break;
                            }
                        }
                    }
                }
                while let Ok(cmd) = rx.try_recv() {
                    apply_notif_cmd(l, cmd);
                    changed.store(true, Ordering::Relaxed);
                }
            }
        });
    }

    fn pump_messages() {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// Wait for a WinRT async op with a hard timeout (v15: the
    /// old unbounded .get() is a prime hang suspect). Returns
    /// Err(message) on timeout/failure instead of blocking.
    fn wait_async<T>(
        op: &windows_future::IAsyncOperation<T>,
        timeout: Duration,
    ) -> std::result::Result<T, String>
    where
        T: windows::core::RuntimeType,
    {
        use windows_future::AsyncStatus;
        let start = std::time::Instant::now();
        loop {
            match op.Status() {
                Ok(AsyncStatus::Completed) => {
                    return op.GetResults().map_err(|e| format!("{e}"));
                }
                Ok(AsyncStatus::Error) => {
                    return Err("Windows returned an error".into());
                }
                Ok(AsyncStatus::Canceled) => return Err("Request canceled".into()),
                _ => {
                    if start.elapsed() >= timeout {
                        let _ = op.Cancel();
                        return Err(format!(
                            "Timed out after {}s waiting for Windows",
                            timeout.as_secs()
                        ));
                    }
                    pump_messages();
                    std::thread::sleep(Duration::from_millis(25));
                }
            }
        }
    }

    fn access_label(
        s: Option<windows::UI::Notifications::Management::UserNotificationListenerAccessStatus>,
    ) -> &'static str {
        use windows::UI::Notifications::Management::UserNotificationListenerAccessStatus as A;
        match s {
            Some(A::Allowed) => "Allowed",
            Some(A::Denied) => "Denied",
            Some(A::Unspecified) => "Not asked yet",
            _ => "Unknown",
        }
    }

    /// Click a notification -> open its app (v16). Routes:
    /// 1. IApplicationActivationManager::ActivateApplication(AUMID)
    /// 2. explorer.exe shell:AppsFolder\<AUMID>
    /// 3. Action Center fallback.
    fn open_notification_app(app_id: &str, _app: &str) {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::*;
        if !app_id.is_empty() {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                if let Ok(mgr) = CoCreateInstance::<_, IApplicationActivationManager>(
                    &ApplicationActivationManager,
                    None,
                    CLSCTX_LOCAL_SERVER,
                ) {
                    let wide: Vec<u16> = app_id.encode_utf16().chain([0]).collect();
                    if mgr
                        .ActivateApplication(PCWSTR(wide.as_ptr()), PCWSTR::null(), AO_NONE)
                        .is_ok()
                    {
                        return;
                    }
                }
                let target = format!("shell:AppsFolder\\{app_id}");
                let wide: Vec<u16> = target.encode_utf16().chain([0]).collect();
                let op: Vec<u16> = "open".encode_utf16().chain([0]).collect();
                let h = ShellExecuteW(
                    None,
                    PCWSTR(op.as_ptr()),
                    PCWSTR(wide.as_ptr()),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
                if h.0 as isize > 32 {
                    return;
                }
            }
        }
        // Fallback: open Action Center.
        unsafe {
            let wide: Vec<u16> = "ms-actioncenter:".encode_utf16().chain([0]).collect();
            let op: Vec<u16> = "open".encode_utf16().chain([0]).collect();
            let _ = ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(wide.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    }

    fn apply_notif_cmd(
        listener: &windows::UI::Notifications::Management::UserNotificationListener,
        cmd: NotifCmd,
    ) {
        use windows::UI::Notifications::NotificationKinds;
        match cmd {
            NotifCmd::Open { app_id, app } => open_notification_app(&app_id, &app),
            NotifCmd::Dismiss(id) => {
                if listener.RemoveNotification(id).is_err() {
                    std::thread::sleep(Duration::from_millis(60));
                    let _ = listener.RemoveNotification(id);
                }
            }
            NotifCmd::ClearAll => {
                if listener.ClearNotifications().is_err() {
                    if let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) {
                        if let Ok(list) = wait_async(&op, Duration::from_secs(3)) {
                            for n in list {
                                if let Ok(id) = n.Id() {
                                    let _ = listener.RemoveNotification(id);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Fetch current toasts, newest first. Per-item failures
    /// degrade to fallbacks; only a fetch-level failure errors.
    fn fetch_notifications(
        listener: &windows::UI::Notifications::Management::UserNotificationListener,
        logo_cache: &mut std::collections::HashMap<String, Vec<u8>>,
    ) -> std::result::Result<Vec<NotifItem>, String> {
        use windows::UI::Notifications::*;
        let op = listener
            .GetNotificationsAsync(NotificationKinds::Toast)
            .map_err(|e| format!("GetNotifications failed: {e}"))?;
        let list = wait_async(&op, Duration::from_secs(4))
            .map_err(|m| format!("GetNotifications: {m}"))?;
        let mut items = Vec::new();
        for n in list {
            let id = n.Id().unwrap_or(0);
            let display = n.AppInfo().and_then(|a| a.DisplayInfo()).ok();
            let app = display
                .as_ref()
                .and_then(|d| d.DisplayName().ok())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "App".into());
            let icon_png = match logo_cache.get(&app) {
                Some(bytes) => Some(bytes.clone()),
                None => {
                    let fetched = display.as_ref().and_then(|d| {
                        [96.0f32, 64.0, 48.0, 32.0, 256.0].iter().find_map(|&sz| {
                            d.GetLogo(windows::Foundation::Size {
                                Width: sz,
                                Height: sz,
                            })
                            .ok()
                            .and_then(|r| read_thumbnail((&r).into()))
                        })
                    });
                    if let Some(bytes) = &fetched {
                        logo_cache.insert(app.clone(), bytes.clone());
                    }
                    fetched
                }
            };
            let mut texts = Vec::new();
            // Per-item fallback (v15 review): the old `?` here
            // aborted the ENTIRE fetch if the binding template
            // lookup failed — one bad toast killed the list.
            let binding = KnownNotificationBindings::ToastGeneric()
                .ok()
                .and_then(|tpl| {
                    n.Notification()
                        .and_then(|t| t.Visual())
                        .and_then(|v| v.GetBinding(&tpl))
                        .ok()
                });
            if let Some(binding) = binding {
                if let Ok(elements) = binding.GetTextElements() {
                    for el in elements {
                        if let Ok(t) = el.Text() {
                            texts.push(t.to_string());
                        }
                    }
                }
            }
            let title = texts.first().cloned().unwrap_or_default();
            let body = texts[1.min(texts.len())..].join(" ");
            let time_hhmm = n
                .CreationTime()
                .map(|dt| filetime_hhmm(dt.UniversalTime))
                .unwrap_or_default();
            let app_id = n
                .AppInfo()
                .and_then(|a| a.AppUserModelId())
                .map(|v| v.to_string())
                .unwrap_or_default();
            items.push(NotifItem {
                id,
                app,
                title,
                body,
                time_hhmm,
                icon_png,
                app_id,
            });
        }
        items.reverse(); // newest first
        Ok(items)
    }

    fn filetime_hhmm(universal_100ns: i64) -> String {
        use windows::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
        use windows::Win32::System::Time::*;
        unsafe {
            let ft = FILETIME {
                dwLowDateTime: (universal_100ns as u64 & 0xffff_ffff) as u32,
                dwHighDateTime: (universal_100ns as u64 >> 32) as u32,
            };
            let mut local = FILETIME::default();
            let mut st = SYSTEMTIME::default();
            if FileTimeToLocalFileTime(&ft, &mut local).is_ok()
                && FileTimeToSystemTime(&local, &mut st).is_ok()
            {
                return format_hm(st.wHour, st.wMinute, windows_uses_12h());
            }
        }
        String::new()
    }

    // ---------- Connected devices + battery ----------
    // v7 bug: battery was read as "System.Devices.BatteryLife" from
    // the Bluetooth association endpoint, where Windows does not
    // publish it, and polling was every 20s — so devices appeared
    // late and battery never showed. The level Windows Settings
    // shows for classic Bluetooth (headphones via Hands-Free) is
    // DEVPKEY_Bluetooth_Battery {104EA319-6EE2-4701-BD47-
    // 8DDBF425BBE5} pid 2, published on a PnP service node
    // (e.g. "<name> Hands-Free AG"), joined to the physical device
    // by ContainerId. v8 routes, merged:
    //  1. SetupAPI sweep of present PnP nodes: battery property +
    //     container + friendly name (classic BT headphones etc.)
    //  2. WinRT connected classic + BLE association endpoints
    //     (names/kind, container id, BatteryLife/BatteryLifePercent
    //     if present)
    //  3. BLE GATT Battery Service 0x180F / level 0x2A19 for BLE
    //     devices still missing a level (3s timeout, off-thread)
    // Refresh: immediately on page open, every 2.5s while the
    // Devices page is visible, every 15s in background.
    pub fn spawn_devices(tx: Sender<Vec<DeviceItem>>, rx: Receiver<DeviceCmd>) {
        std::thread::spawn(move || {
            // WinRT calls (DeviceInformation/Bluetooth) need an
            // initialized apartment on this thread; without it
            // FindAllAsync can fail silently and the list stays
            // empty (suspected contributor to the v9 empty list).
            unsafe {
                let _ = windows::Win32::System::WinRT::RoInitialize(
                    windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                );
            }
            let mut fast = false;
            loop {
                let items = fetch_devices();
                if tx.send(items).is_err() {
                    return;
                }
                let wait = if fast { 2500 } else { 15000 };
                match rx.recv_timeout(Duration::from_millis(wait)) {
                    Ok(DeviceCmd::Refresh) => {}
                    Ok(DeviceCmd::SetFast(f)) => fast = f,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(_) => {}
                }
                // Drain queued control messages without extra fetches.
                while let Ok(cmd) = rx.try_recv() {
                    if let DeviceCmd::SetFast(f) = cmd {
                        fast = f;
                    }
                }
            }
        });
    }

    struct RawDevice {
        name: String,
        kind: String,
        battery: Option<u8>,
        container: Option<String>,
        ble_id: Option<String>,
    }

    fn fetch_devices() -> Vec<DeviceItem> {
        // v10: connected-only, but NOT via one selector. v9 made
        // the WinRT connected-status selectors the sole source
        // and they returned nothing on the user's PC while his
        // headphones were connected ("No connected Bluetooth
        // devices"). Now several independent routes, each device
        // admitted only with a positive connected signal:
        //  1. WinRT connected + paired selectors (classic & LE),
        //     per-device IsConnected / ConnectionStatus check.
        //  2. Classic Bluetooth API BluetoothFindFirstDevice
        //     with fReturnConnected (fConnected flag per device).
        //  3. SetupAPI PnP nodes (battery DEVPKEY etc.) admitted
        //     only if the name matches a connected classic
        //     device, the container matches a WinRT-connected
        //     device, or it has a battery value AND an active
        //     audio endpoint of the same name (headphones that
        //     are actually in use). Paired-but-disconnected
        //     devices have none of these signals and stay out.
        let mut merged = winrt_devices();
        let classic = classic_connected_names();
        for name in &classic {
            let key = clean_device_name(name).to_lowercase();
            if !merged
                .iter()
                .any(|d| clean_device_name(&d.name).to_lowercase() == key)
            {
                merged.push(RawDevice {
                    name: name.clone(),
                    kind: "Bluetooth".into(),
                    battery: None,
                    container: None,
                    ble_id: None,
                });
            }
        }
        let audio = active_audio_names();
        let pnp = setupapi_devices();
        for cand in &pnp {
            let cand_key = clean_device_name(&cand.name).to_lowercase();
            if cand_key.is_empty() {
                continue;
            }
            let matches_connected = classic
                .iter()
                .any(|n| clean_device_name(n).to_lowercase() == cand_key)
                || merged.iter().any(|d| {
                    device_key(d) == device_key(cand)
                        || clean_device_name(&d.name).to_lowercase() == cand_key
                });
            let in_use_audio = cand.battery.is_some()
                && audio.iter().any(|a| {
                    let a = a.to_lowercase();
                    a.contains(&cand_key) || cand_key.contains(&a)
                });
            if !matches_connected && !in_use_audio {
                continue;
            }
            // Join battery onto the connected entry, or admit the
            // PnP node itself when it carries the connected
            // signal (classic-name / active-audio match).
            if let Some(existing) = merged.iter_mut().find(|d| {
                device_key(d) == device_key(cand)
                    || clean_device_name(&d.name).to_lowercase() == cand_key
            }) {
                if existing.battery.is_none() {
                    existing.battery = cand.battery;
                }
                if existing.container.is_none() {
                    existing.container = cand.container.clone();
                }
            } else {
                merged.push(RawDevice {
                    name: cand.name.clone(),
                    kind: cand.kind.clone(),
                    battery: cand.battery,
                    container: cand.container.clone(),
                    ble_id: None,
                });
            }
        }
        // Dedupe connected endpoints (classic + LE views of the
        // same physical device), keeping any battery value.
        let mut deduped_raw: Vec<RawDevice> = Vec::new();
        for d in merged {
            let key = device_key(&d);
            if let Some(existing) = deduped_raw.iter_mut().find(|e| device_key(e) == key) {
                if existing.battery.is_none() {
                    existing.battery = d.battery;
                }
                if existing.ble_id.is_none() {
                    existing.ble_id = d.ble_id;
                }
            } else {
                deduped_raw.push(d);
            }
        }
        // GATT battery for connected BLE devices still missing one.
        for d in deduped_raw.iter_mut() {
            if d.battery.is_none() {
                if let Some(id) = &d.ble_id {
                    d.battery = gatt_battery(id);
                }
            }
        }
        let mut out: Vec<DeviceItem> = deduped_raw
            .into_iter()
            .map(|d| DeviceItem {
                name: clean_device_name(&d.name),
                kind: d.kind,
                battery: d.battery.filter(|b| *b <= 100),
            })
            .filter(|d| !d.name.is_empty() && !is_generic_bt_node(&d.name))
            .collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let mut deduped: Vec<DeviceItem> = Vec::new();
        for d in out {
            if let Some(existing) = deduped
                .iter_mut()
                .find(|e: &&mut DeviceItem| e.name.eq_ignore_ascii_case(&d.name))
            {
                if existing.battery.is_none() {
                    existing.battery = d.battery;
                }
            } else {
                deduped.push(d);
            }
        }
        deduped
    }

    /// Classic Bluetooth connected devices via bluetoothapis:
    /// BluetoothFindFirstDevice with fReturnConnected, checking
    /// fConnected per device. Independent of WinRT selectors.
    fn classic_connected_names() -> Vec<String> {
        use windows::Win32::Devices::Bluetooth::*;
        let mut out = Vec::new();
        unsafe {
            let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
                dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
                fReturnAuthenticated: true.into(),
                fReturnRemembered: true.into(),
                fReturnUnknown: false.into(),
                fReturnConnected: true.into(),
                fIssueInquiry: false.into(),
                cTimeoutMultiplier: 0,
                hRadio: HANDLE::default(),
            };
            let mut info = BLUETOOTH_DEVICE_INFO {
                dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                ..Default::default()
            };
            let Ok(find) = BluetoothFindFirstDevice(&params, &mut info) else {
                return out;
            };
            loop {
                if info.fConnected.as_bool() {
                    let end = info
                        .szName
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(info.szName.len());
                    let name = String::from_utf16_lossy(&info.szName[..end])
                        .trim()
                        .to_string();
                    if !name.is_empty() && !out.contains(&name) {
                        out.push(name);
                    }
                }
                info = BLUETOOTH_DEVICE_INFO {
                    dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
                    ..Default::default()
                };
                if BluetoothFindNextDevice(find, &mut info).is_err() {
                    break;
                }
            }
            let _ = BluetoothFindDeviceClose(find);
        }
        out
    }

    /// Names of ACTIVE audio endpoints (render + capture), e.g.
    /// "Headphones (WH-1000XM5)". A Bluetooth PnP node with a
    /// battery value whose name appears here is connected and
    /// in use, even if every Bluetooth selector missed it.
    fn active_audio_names() -> Vec<String> {
        use windows::Devices::Enumeration::DeviceInformation;
        use windows::Media::Devices::MediaDevice;
        let mut out = Vec::new();
        for selector in [
            MediaDevice::GetAudioRenderSelector(),
            MediaDevice::GetAudioCaptureSelector(),
        ] {
            let Ok(selector) = selector else { continue };
            let Ok(list) =
                DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|o| o.get())
            else {
                continue;
            };
            for dev in list {
                if let Ok(name) = dev.Name() {
                    let name = name.to_string();
                    if !name.is_empty() && !out.contains(&name) {
                        out.push(name);
                    }
                }
            }
        }
        out
    }

    fn device_key(d: &RawDevice) -> String {
        if let Some(c) = &d.container {
            if !c.is_empty() && c != "{00000000-0000-0000-0000-000000000000}" {
                return format!("c:{}", c.to_lowercase());
            }
        }
        format!("n:{}", clean_device_name(&d.name).to_lowercase())
    }

    fn clean_device_name(name: &str) -> String {
        let mut n = name.trim().to_string();
        for suffix in [
            " Hands-Free AG",
            " Hands-Free",
            " Stereo",
            " AVRCP",
            " A2DP",
            " LE",
        ] {
            if let Some(stripped) = n.strip_suffix(suffix) {
                n = stripped.trim().to_string();
            }
        }
        n
    }

    fn setupapi_devices() -> Vec<RawDevice> {
        use windows::Win32::Devices::DeviceAndDriverInstallation::*;
        use windows::Win32::Devices::Properties::*;
        let mut out = Vec::new();
        unsafe {
            let Ok(set) =
                SetupDiGetClassDevsW(None, PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_ALLCLASSES)
            else {
                return out;
            };
            // DEVPKEY_Bluetooth_Battery: {104EA319-6EE2-4701-BD47-8DDBF425BBE5} pid 2
            let battery_key = DEVPROPKEY {
                fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
                pid: 2,
            };
            let mut index = 0u32;
            loop {
                let mut data = SP_DEVINFO_DATA {
                    cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                    ..Default::default()
                };
                if SetupDiEnumDeviceInfo(set, index, &mut data).is_err() {
                    break;
                }
                index += 1;
                // Instance id decides if this node is Bluetooth-ish.
                let mut id_buf = [0u16; 512];
                let instance =
                    if SetupDiGetDeviceInstanceIdW(set, &data, Some(&mut id_buf), None).is_ok() {
                        let end = id_buf.iter().position(|&c| c == 0).unwrap_or(id_buf.len());
                        String::from_utf16_lossy(&id_buf[..end])
                    } else {
                        String::new()
                    };
                let upper = instance.to_uppercase();
                let is_bt = upper.starts_with("BTHENUM\\")
                    || upper.starts_with("BTHLE\\")
                    || upper.starts_with("BTHLEDEVICE\\");
                let battery = devprop_byte(set, &data, &battery_key).filter(|b| *b <= 100);
                if !is_bt && battery.is_none() {
                    continue;
                }
                let name = devprop_string(set, &data, &DEVPKEY_Device_FriendlyName)
                    .or_else(|| devprop_string(set, &data, &DEVPKEY_Device_DeviceDesc))
                    .unwrap_or_default();
                if name.is_empty() || is_generic_bt_node(&name) {
                    continue;
                }
                let container =
                    devprop_guid(set, &data, &DEVPKEY_Device_ContainerId).map(|g| format!("{g:?}"));
                out.push(RawDevice {
                    name,
                    kind: if upper.starts_with("BTHLE") {
                        "Bluetooth LE".into()
                    } else {
                        "Bluetooth".into()
                    },
                    battery,
                    container,
                    ble_id: None,
                });
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
        out
    }

    fn is_generic_bt_node(name: &str) -> bool {
        let n = name.to_lowercase();
        n.contains("bluetooth device (")
            || n.contains("bluetooth le generic")
            || n.contains("microsoft bluetooth")
            || n.contains("bluetooth radio")
            || n.contains("generic attribute")
            || n.contains("device information service")
            || n.ends_with(" enumerator")
    }

    unsafe fn devprop_bytes(
        set: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
        data: &windows::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA,
        key: &DEVPROPKEY,
    ) -> Option<Vec<u8>> {
        use windows::Win32::Devices::DeviceAndDriverInstallation::SetupDiGetDevicePropertyW;
        use windows::Win32::Devices::Properties::DEVPROPTYPE;
        let mut ty = DEVPROPTYPE::default();
        let mut needed = 0u32;
        let _ = SetupDiGetDevicePropertyW(set, data, key, &mut ty, None, Some(&mut needed), 0);
        if needed == 0 || needed > 8192 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        SetupDiGetDevicePropertyW(
            set,
            data,
            key,
            &mut ty,
            Some(&mut buf),
            Some(&mut needed),
            0,
        )
        .ok()?;
        buf.truncate(needed as usize);
        Some(buf)
    }

    unsafe fn devprop_byte(
        set: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
        data: &windows::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA,
        key: &DEVPROPKEY,
    ) -> Option<u8> {
        devprop_bytes(set, data, key)?.first().copied()
    }

    unsafe fn devprop_string(
        set: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
        data: &windows::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA,
        key: &DEVPROPKEY,
    ) -> Option<String> {
        let bytes = devprop_bytes(set, data, key)?;
        let wide: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&wide);
        let s = s.trim_end_matches('\0').trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }

    unsafe fn devprop_guid(
        set: windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
        data: &windows::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA,
        key: &DEVPROPKEY,
    ) -> Option<GUID> {
        let bytes = devprop_bytes(set, data, key)?;
        if bytes.len() < 16 {
            return None;
        }
        Some(GUID::from_values(
            u32::from_le_bytes(bytes[0..4].try_into().ok()?),
            u16::from_le_bytes(bytes[4..6].try_into().ok()?),
            u16::from_le_bytes(bytes[6..8].try_into().ok()?),
            bytes[8..16].try_into().ok()?,
        ))
    }

    fn winrt_devices() -> Vec<RawDevice> {
        use windows::Devices::Bluetooth::*;
        use windows::Devices::Enumeration::*;
        use windows::Foundation::IPropertyValue;
        let mut out = Vec::new();
        // Connected selectors AND paired selectors: on the
        // user's PC the connected selectors alone returned
        // nothing for a connected headset (v9 empty list), so
        // paired devices are enumerated too and each one must
        // prove it is connected (IsConnected property, else
        // BluetoothDevice/BluetoothLEDevice ConnectionStatus).
        // Paired-but-disconnected devices fail that check.
        let selectors: Vec<(Result<HSTRING>, &str, bool, bool)> = vec![
            (
                BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
                    BluetoothConnectionStatus::Connected,
                ),
                "Bluetooth",
                false,
                true,
            ),
            (
                BluetoothDevice::GetDeviceSelectorFromPairingState(true),
                "Bluetooth",
                false,
                false,
            ),
            (
                BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
                    BluetoothConnectionStatus::Connected,
                ),
                "Bluetooth LE",
                true,
                true,
            ),
            (
                BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
                "Bluetooth LE",
                true,
                false,
            ),
        ];
        for (selector, kind, is_ble, from_connected_selector) in selectors {
            let Ok(selector) = selector else { continue };
            let props: windows_collections::IIterable<HSTRING> = vec![
                HSTRING::from("System.Devices.Aep.ContainerId"),
                HSTRING::from("System.Devices.Aep.IsConnected"),
                HSTRING::from("System.Devices.BatteryLife"),
                HSTRING::from("System.Devices.BatteryLifePercent"),
                HSTRING::from("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2"),
            ]
            .into();
            let Ok(list) =
                DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&selector, &props)
                    .and_then(|o| o.get())
            else {
                continue;
            };
            for dev in list {
                let name = dev.Name().map(|s| s.to_string()).unwrap_or_default();
                if name.is_empty() || is_generic_bt_node(&name) {
                    continue;
                }
                let id = dev.Id().ok().map(|s| s.to_string());
                let mut battery = None;
                let mut container = None;
                let mut is_connected_prop: Option<bool> = None;
                if let Ok(map) = dev.Properties() {
                    if let Ok(value) = map.Lookup(&HSTRING::from("System.Devices.Aep.IsConnected"))
                    {
                        if let Ok(pv) = value.cast::<IPropertyValue>() {
                            is_connected_prop = pv.GetBoolean().ok();
                        }
                    }
                    for key in [
                        "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2",
                        "System.Devices.BatteryLife",
                        "System.Devices.BatteryLifePercent",
                    ] {
                        if battery.is_some() {
                            break;
                        }
                        if let Ok(value) = map.Lookup(&HSTRING::from(key)) {
                            if let Ok(pv) = value.cast::<IPropertyValue>() {
                                battery = pv.GetUInt8().ok().filter(|b| *b <= 100).or_else(|| {
                                    pv.GetInt32()
                                        .ok()
                                        .filter(|v| (0..=100).contains(v))
                                        .map(|v| v as u8)
                                });
                            }
                        }
                    }
                    if let Ok(value) = map.Lookup(&HSTRING::from("System.Devices.Aep.ContainerId"))
                    {
                        if let Ok(pv) = value.cast::<IPropertyValue>() {
                            if let Ok(g) = pv.GetGuid() {
                                container = Some(format!("{g:?}"));
                            }
                        }
                    }
                }
                // Connected proof, strongest first.
                let connected = match is_connected_prop {
                    Some(v) => v,
                    None if from_connected_selector => true,
                    None => match (&id, is_ble) {
                        (Some(id), false) => BluetoothDevice::FromIdAsync(&HSTRING::from(id))
                            .and_then(|o| o.get())
                            .and_then(|d| d.ConnectionStatus())
                            .map(|st| st == BluetoothConnectionStatus::Connected)
                            .unwrap_or(false),
                        (Some(id), true) => BluetoothLEDevice::FromIdAsync(&HSTRING::from(id))
                            .and_then(|o| o.get())
                            .and_then(|d| d.ConnectionStatus())
                            .map(|st| st == BluetoothConnectionStatus::Connected)
                            .unwrap_or(false),
                        _ => false,
                    },
                };
                if !connected {
                    continue;
                }
                // Skip duplicates from the paired selector when
                // the connected selector already found this one.
                let dup = out.iter().any(|e: &RawDevice| {
                    clean_device_name(&e.name).eq_ignore_ascii_case(&clean_device_name(&name))
                        && e.kind == kind
                });
                if dup {
                    continue;
                }
                out.push(RawDevice {
                    name,
                    kind: kind.to_string(),
                    battery,
                    container,
                    ble_id: if is_ble { id } else { None },
                });
            }
        }
        out
    }

    /// BLE GATT Battery Service (0x180F) level (0x2A19), with a
    /// hard 3s timeout so a sleepy device cannot stall the list.
    fn gatt_battery(device_id: &str) -> Option<u8> {
        let id = device_id.to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            unsafe {
                let _ = windows::Win32::System::WinRT::RoInitialize(
                    windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                );
            }
            let _ = tx.send(gatt_battery_inner(&id));
        });
        rx.recv_timeout(Duration::from_secs(3)).ok().flatten()
    }

    fn gatt_battery_inner(device_id: &str) -> Option<u8> {
        use windows::Devices::Bluetooth::BluetoothLEDevice;
        use windows::Storage::Streams::DataReader;
        let device = BluetoothLEDevice::FromIdAsync(&HSTRING::from(device_id))
            .ok()?
            .get()
            .ok()?;
        let service_uuid = GUID::from_u128(0x0000180f_0000_1000_8000_00805f9b34fb);
        let services = device
            .GetGattServicesForUuidAsync(service_uuid)
            .ok()?
            .get()
            .ok()?
            .Services()
            .ok()?;
        let service = services.into_iter().next()?;
        let char_uuid = GUID::from_u128(0x00002a19_0000_1000_8000_00805f9b34fb);
        let chars = service
            .GetCharacteristicsForUuidAsync(char_uuid)
            .ok()?
            .get()
            .ok()?
            .Characteristics()
            .ok()?;
        let characteristic = chars.into_iter().next()?;
        let result = characteristic.ReadValueAsync().ok()?.get().ok()?;
        let buffer = result.Value().ok()?;
        let reader = DataReader::FromBuffer(&buffer).ok()?;
        let level = reader.ReadByte().ok()?;
        if level <= 100 {
            Some(level)
        } else {
            None
        }
    }

    // ---------- System peeks: volume / brightness / locks / layout / battery / mic ----------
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
                    if let Some((ac, pct)) = read_power() {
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
            for name in ["LastUsedTimeStop"] {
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
                    let start_name: Vec<u16> =
                        "LastUsedTimeStart".encode_utf16().chain([0]).collect();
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
    // ---------- System tray ----------
    // Hidden message window + Shell_NotifyIcon on its own thread, so the
    // notch is a real background program: tray menu can open Settings,
    // show/hide the notch, or quit.
    const WM_TRAY: u32 = WM_APP + 1;
    const ID_OPEN_SETTINGS: usize = 1001;
    const ID_TOGGLE: usize = 1002;
    const ID_QUIT: usize = 1003;

    struct TrayState {
        tx: Sender<TrayCmd>,
    }

    pub fn spawn_tray(tx: Sender<TrayCmd>) {
        std::thread::spawn(move || unsafe {
            use windows::Win32::System::LibraryLoader::GetModuleHandleW;
            use windows::Win32::UI::Shell::*;
            let Ok(hmodule) = GetModuleHandleW(None) else {
                return;
            };
            let hinstance: HINSTANCE = hmodule.into();
            let class_name = w!("TinyNotchTray");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wndproc),
                hInstance: hinstance,
                lpszClassName: class_name,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return;
            }
            let state = Box::new(TrayState { tx });
            let state_ptr = Box::into_raw(state);
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class_name,
                w!("Tiny Notch"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance),
                Some(state_ptr as *const core::ffi::c_void),
            ) else {
                return;
            };
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY,
                hIcon: make_tray_icon(),
                ..Default::default()
            };
            let tip: Vec<u16> = "Tiny Notch".encode_utf16().collect();
            nid.szTip[..tip.len()].copy_from_slice(&tip);
            if !Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                crate::log::warn("tray icon add failed");
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        });
    }

    /// Build a 32x32 HICON from the embedded app icon PNG.
    unsafe fn make_tray_icon() -> HICON {
        use windows::Win32::Graphics::Gdi::*;
        let fallback = || LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
        let Ok(img) = image::load_from_memory(include_bytes!("../assets/icon/icon-64.png")) else {
            return fallback();
        };
        let img = img
            .resize_exact(32, 32, image::imageops::FilterType::Triangle)
            .to_rgba8();
        // BGRA pixel buffer for a 32bpp DIB section.
        let mut bgra = Vec::with_capacity(32 * 32 * 4);
        for px in img.pixels() {
            bgra.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(color) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return fallback();
        };
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        let mask = CreateBitmap(32, 32, 1, 1, None);
        let info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info).unwrap_or_else(|_| fallback());
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }

    unsafe extern "system" fn tray_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CREATE => {
                let create = lparam.0 as *const CREATESTRUCTW;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*create).lpCreateParams as isize);
                LRESULT(0)
            }
            WM_TRAY => {
                let event = lparam.0 as u32 & 0xffff;
                if event == WM_RBUTTONUP || event == WM_LBUTTONUP {
                    show_tray_menu(hwnd);
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = wparam.0 & 0xffff;
                let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TrayState;
                if !state.is_null() {
                    let cmd = match id {
                        ID_OPEN_SETTINGS => Some(TrayCmd::OpenSettings),
                        ID_TOGGLE => Some(TrayCmd::ToggleVisible),
                        ID_QUIT => Some(TrayCmd::Quit),
                        _ => None,
                    };
                    if let Some(cmd) = cmd {
                        let _ = (*state).tx.send(cmd);
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn show_tray_menu(hwnd: HWND) {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, ID_OPEN_SETTINGS, w!("Open Settings"));
        let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE, w!("Show / Hide Notch"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Quit Tiny Notch"));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Required so the menu dismisses when clicking elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, Some(0), hwnd, None);
        let _ = DestroyMenu(menu);
    }

    // ---------- Shortcuts / Shelf helpers (v15) ----------
    pub fn launch_program(path: &str) {
        use windows::Win32::UI::Shell::ShellExecuteW;
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
    }

    /// Installed apps from Start Menu shortcuts (v16): direct
    /// list instead of a file picker to Desktop. Scans
    /// ProgramData + AppData Start Menu Programs recursively
    /// for .lnk, dedupes by name, sorted.
    pub fn installed_apps() -> Vec<(String, String)> {
        let mut roots = Vec::new();
        for var in ["ProgramData", "APPDATA"] {
            if let Ok(base) = std::env::var(var) {
                roots.push(
                    std::path::PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"),
                );
            }
        }
        let mut out: Vec<(String, String)> = Vec::new();
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>, depth: u32) {
            if depth > 4 {
                return;
            }
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out, depth + 1);
                } else if p
                    .extension()
                    .map(|x| x.eq_ignore_ascii_case("lnk"))
                    .unwrap_or(false)
                {
                    let name = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let low = name.to_lowercase();
                    if name.is_empty() || low.contains("uninstall") || low.contains("help") {
                        continue;
                    }
                    if !out.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                        out.push((name, p.to_string_lossy().into_owned()));
                    }
                }
            }
        }
        for r in &roots {
            walk(r, &mut out, 0);
        }
        out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        out
    }

    pub fn pick_program() -> Option<String> {
        pick_file(
            "Programs (*.exe;*.lnk)\0*.exe;*.lnk\0All files (*.*)\0*.*\0\0",
            "Choose a program",
        )
    }

    pub fn pick_gif() -> Option<String> {
        pick_file("GIF images (*.gif)\0*.gif\0\0", "Choose an idle GIF")
    }

    fn pick_file(filter_str: &str, title_str: &str) -> Option<String> {
        use windows::Win32::UI::Controls::Dialogs::*;
        unsafe {
            let mut buf = vec![0u16; 1024];
            let filter: Vec<u16> = format!("{filter_str}\0").encode_utf16().collect();
            let title: Vec<u16> = format!("{title_str}\0").encode_utf16().collect();
            let mut ofn = OPENFILENAMEW {
                lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
                lpstrFilter: PCWSTR(filter.as_ptr()),
                lpstrFile: PWSTR(buf.as_mut_ptr()),
                nMaxFile: buf.len() as u32,
                lpstrTitle: PCWSTR(title.as_ptr()),
                Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
                ..Default::default()
            };
            if GetOpenFileNameW(&mut ofn).as_bool() {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let path = String::from_utf16_lossy(&buf[..end]);
                if path.is_empty() {
                    None
                } else {
                    Some(path)
                }
            } else {
                None
            }
        }
    }

    /// v19 real app icon: SHGetFileInfoW large icon for an
    /// .exe/.lnk, converted HICON -> RGBA via GetIconInfo +
    /// GetDIBits on the color bitmap (mask fixes alpha for
    /// icons without an alpha channel). None on any failure;
    /// callers fall back to the initial-letter tile.
    pub fn app_icon_rgba(path: &str) -> Option<(u32, u32, Vec<u8>)> {
        use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
        use windows::Win32::UI::Shell::*;
        unsafe {
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut sfi = SHFILEINFOW::default();
            let ok = SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut sfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if ok == 0 || sfi.hIcon.is_invalid() {
                return None;
            }
            let result = icon_to_rgba(sfi.hIcon);
            let _ = DestroyIcon(sfi.hIcon);
            result
        }
    }

    unsafe fn icon_to_rgba(hicon: HICON) -> Option<(u32, u32, Vec<u8>)> {
        use windows::Win32::Graphics::Gdi::*;
        let mut info = ICONINFO::default();
        GetIconInfo(hicon, &mut info).ok()?;
        let cleanup = |info: &ICONINFO| {
            if !info.hbmColor.is_invalid() {
                let _ = DeleteObject(info.hbmColor.into());
            }
            if !info.hbmMask.is_invalid() {
                let _ = DeleteObject(info.hbmMask.into());
            }
        };
        if info.hbmColor.is_invalid() {
            cleanup(&info);
            return None;
        }
        let mut bmp = BITMAP::default();
        if GetObjectW(
            info.hbmColor.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut core::ffi::c_void),
        ) == 0
        {
            cleanup(&info);
            return None;
        }
        let (w, h) = (bmp.bmWidth, bmp.bmHeight);
        if w <= 0 || h <= 0 || w > 256 || h > 256 {
            cleanup(&info);
            return None;
        }
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            cleanup(&info);
            return None;
        }
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            hdc,
            info.hbmColor,
            0,
            h as u32,
            Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        // Mask bitmap (1bpp): 1 = transparent. Read it too so
        // icons without alpha still get correct transparency.
        let mut mask = vec![0u8; (w * h * 4) as usize];
        let mut mask_bmi = bmi;
        let mask_lines = if info.hbmMask.is_invalid() {
            0
        } else {
            GetDIBits(
                hdc,
                info.hbmMask,
                0,
                h as u32,
                Some(mask.as_mut_ptr() as *mut core::ffi::c_void),
                &mut mask_bmi,
                DIB_RGB_COLORS,
            )
        };
        let _ = DeleteDC(hdc);
        cleanup(&info);
        if lines == 0 {
            return None;
        }
        let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
        let mut rgba = Vec::with_capacity(bgra.len());
        for (i, px) in bgra.chunks_exact(4).enumerate() {
            let mut a = px[3];
            if !has_alpha {
                a = if mask_lines != 0 && mask[i * 4] != 0 {
                    0
                } else {
                    255
                };
            }
            rgba.extend_from_slice(&[px[2], px[1], px[0], a]);
        }
        Some((w as u32, h as u32, rgba))
    }

    /// OLE drag-out for the Shelf: CF_HDROP data object with the
    /// stored copy, DoDragDrop COPY effect. Runs on the UI
    /// thread (modal drag loop) like Explorer drags.
    pub fn start_file_drag(path: &std::path::Path) {
        use windows::Win32::System::Com::*;
        use windows::Win32::System::Ole::*;
        unsafe {
            let _ = OleInitialize(None);
            let data: IDataObject = FileDataObject {
                path_wide: path.to_string_lossy().encode_utf16().collect(),
            }
            .into();
            let source: IDropSource = FileDropSource.into();
            let mut effect = DROPEFFECT::default();
            let _ = DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect);
        }
    }

    #[windows::core::implement(windows::Win32::System::Com::IDataObject)]
    struct FileDataObject {
        path_wide: Vec<u16>,
    }

    impl windows::Win32::System::Com::IDataObject_Impl for FileDataObject_Impl {
        fn GetData(
            &self,
            pformatetcin: *const windows::Win32::System::Com::FORMATETC,
        ) -> windows::core::Result<windows::Win32::System::Com::STGMEDIUM> {
            use windows::Win32::System::Com::*;
            use windows::Win32::System::Memory::*;
            use windows::Win32::System::Ole::CF_HDROP;
            use windows::Win32::UI::Shell::DROPFILES;
            unsafe {
                let fmt = &*pformatetcin;
                if fmt.cfFormat != CF_HDROP.0 as u16 || (fmt.tymed & TYMED_HGLOBAL.0 as u32) == 0 {
                    return Err(windows::core::Error::from_hresult(
                        windows::core::HRESULT(-2147221404), // DV_E_FORMATETC
                    ));
                }
                // DROPFILES + double-null-terminated wide path.
                let header = std::mem::size_of::<DROPFILES>();
                let bytes = header + (self.path_wide.len() + 2) * 2;
                let hglobal = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes)
                    .map_err(|e| windows::core::Error::from_hresult(e.code()))?;
                let ptr = GlobalLock(hglobal) as *mut u8;
                if ptr.is_null() {
                    let _ = GlobalFree(Some(hglobal));
                    return Err(windows::core::Error::from_hresult(
                        windows::core::HRESULT(-2147024882), // E_OUTOFMEMORY
                    ));
                }
                let df = &mut *(ptr as *mut DROPFILES);
                df.pFiles = header as u32;
                df.fWide = BOOL(1);
                let dst = ptr.add(header) as *mut u16;
                std::ptr::copy_nonoverlapping(self.path_wide.as_ptr(), dst, self.path_wide.len());
                // trailing double null already zeroed
                let _ = GlobalUnlock(hglobal);
                Ok(STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: hglobal },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                })
            }
        }
        fn GetDataHere(
            &self,
            _pformatetc: *const windows::Win32::System::Com::FORMATETC,
            _pmedium: *mut windows::Win32::System::Com::STGMEDIUM,
        ) -> windows::core::Result<()> {
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                -2147467263,
            )))
        }
        fn QueryGetData(
            &self,
            pformatetc: *const windows::Win32::System::Com::FORMATETC,
        ) -> windows::core::HRESULT {
            use windows::Win32::System::Ole::CF_HDROP;
            unsafe {
                if (*pformatetc).cfFormat == CF_HDROP.0 as u16 {
                    windows::core::HRESULT(0)
                } else {
                    windows::core::HRESULT(-2147221404)
                }
            }
        }
        fn GetCanonicalFormatEtc(
            &self,
            _pin: *const windows::Win32::System::Com::FORMATETC,
            _pout: *mut windows::Win32::System::Com::FORMATETC,
        ) -> windows::core::HRESULT {
            windows::core::HRESULT(-2147221404)
        }
        fn SetData(
            &self,
            _pformatetc: *const windows::Win32::System::Com::FORMATETC,
            _pmedium: *const windows::Win32::System::Com::STGMEDIUM,
            _frelease: BOOL,
        ) -> windows::core::Result<()> {
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                -2147467263,
            )))
        }
        fn EnumFormatEtc(
            &self,
            _dwdirection: u32,
        ) -> windows::core::Result<windows::Win32::System::Com::IEnumFORMATETC> {
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                -2147467263,
            )))
        }
        fn DAdvise(
            &self,
            _pformatetc: *const windows::Win32::System::Com::FORMATETC,
            _advf: u32,
            _padvsink: windows::core::Ref<'_, windows::Win32::System::Com::IAdviseSink>,
        ) -> windows::core::Result<u32> {
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                -2147221501,
            )))
        }
        fn DUnadvise(&self, _dwconnection: u32) -> windows::core::Result<()> {
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                -2147221501,
            )))
        }
        fn EnumDAdvise(&self) -> windows::core::Result<windows::Win32::System::Com::IEnumSTATDATA> {
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                -2147221501,
            )))
        }
    }

    #[windows::core::implement(windows::Win32::System::Ole::IDropSource)]
    struct FileDropSource;

    impl windows::Win32::System::Ole::IDropSource_Impl for FileDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS,
        ) -> windows::core::HRESULT {
            use windows::Win32::System::SystemServices::MK_LBUTTON;
            if fescapepressed.as_bool() {
                return windows::core::HRESULT(262_401); // DRAGDROP_S_CANCEL
            }
            if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
                return windows::core::HRESULT(262_400); // DRAGDROP_S_DROP
            }
            windows::core::HRESULT(0) // S_OK: keep dragging
        }
        fn GiveFeedback(
            &self,
            _dweffect: windows::Win32::System::Ole::DROPEFFECT,
        ) -> windows::core::HRESULT {
            windows::core::HRESULT(262_402) // DRAGDROP_S_USEDEFAULTCURSORS
        }
    }
}

pub use imp::*;
