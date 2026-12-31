//! Magnifier lens (31 Dec 2026, user request): press the
//! magnifier icon in the pen toolbar column (the pen overlay
//! closes first, then this opens) and a circular ~200px lens
//! follows
//! the mouse, magnifying what is underneath — like the pen
//! overlay, it opens over his actual screen.
//!
//! Implementation: the real Windows Magnification API
//! (WC_MAGNIFIER control inside a topmost layered host window
//! clipped to an ellipse), NOT screen capture + scaling.
//! That means the lens always shows live content (video,
//! animations, the magnified cursor), costs almost no CPU,
//! captures nothing when closed, and cannot feed back on
//! itself (the host is on the magnifier's exclude filter
//! list). The host is click-through (WS_EX_TRANSPARENT), so
//! he can keep clicking/presenting while the lens is up;
//! Esc or right-click exits (low-level hooks, since a
//! click-through window receives no input itself), and the
//! mouse wheel adjusts zoom 1.5x–4x (default 2x) while open.

#[cfg(not(windows))]
pub fn open() {}

#[cfg(windows)]
pub use imp::open;

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::Magnification::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    static LENS_OPEN: AtomicBool = AtomicBool::new(false);
    /// Zoom in tenths (20 = 2.0x), adjusted by the wheel hook.
    static ZOOM_TENTHS: AtomicI32 = AtomicI32::new(20);
    static QUIT: AtomicBool = AtomicBool::new(false);

    const LENS_LOGICAL: f32 = 200.0; // diameter, logical px

    pub fn open() {
        if LENS_OPEN.swap(true, Ordering::SeqCst) {
            // Pressing again closes (toggle, like the pen).
            QUIT.store(true, Ordering::SeqCst);
            return;
        }
        QUIT.store(false, Ordering::SeqCst);
        ZOOM_TENTHS.store(20, Ordering::SeqCst);
        std::thread::spawn(|| unsafe {
            run();
            LENS_OPEN.store(false, Ordering::SeqCst);
        });
    }

    unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && (wparam.0 == WM_KEYDOWN as usize || wparam.0 == WM_SYSKEYDOWN as usize) {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if kb.vkCode == VK_ESCAPE.0 as u32 {
                QUIT.store(true, Ordering::SeqCst);
                return LRESULT(1); // swallow the Esc
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            match wparam.0 as u32 {
                WM_RBUTTONDOWN => {
                    QUIT.store(true, Ordering::SeqCst);
                    return LRESULT(1); // swallow the exiting click
                }
                WM_MOUSEWHEEL => {
                    let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                    let delta = (ms.mouseData >> 16) as i16 as i32;
                    let step = if delta > 0 { 2 } else { -2 };
                    let z = (ZOOM_TENTHS.load(Ordering::SeqCst) + step).clamp(15, 40);
                    ZOOM_TENTHS.store(z, Ordering::SeqCst);
                    return LRESULT(1); // wheel zooms the lens, not the app under it
                }
                _ => {}
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    unsafe extern "system" fn host_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    unsafe fn run() {
        if !MagInitialize().as_bool() {
            crate::log::warn("magnifier: MagInitialize failed");
            return;
        }
        let screen_dc = GetDC(None);
        let dpi = GetDeviceCaps(Some(screen_dc), LOGPIXELSX) as f32;
        let _ = ReleaseDC(None, screen_dc);
        let scale = if dpi > 0.0 {
            (dpi / 96.0).clamp(1.0, 2.5)
        } else {
            1.0
        };
        let lens = (LENS_LOGICAL * scale) as i32;

        // Host window: topmost, layered, click-through, no
        // taskbar button. The magnifier control is its child.
        let Ok(hmodule) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else {
            let _ = MagUninitialize();
            return;
        };
        let hinstance: HINSTANCE = hmodule.into();
        let class_name = w!("TinyNotchMagnifierHost");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(host_wndproc),
            hInstance: hinstance,
            lpszClassName: class_name,
            hbrBackground: HBRUSH::default(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let host = match CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW,
            class_name,
            w!("Brim Magnifier"),
            WS_POPUP,
            cursor.x - lens / 2,
            cursor.y - lens / 2,
            lens,
            lens,
            None,
            None,
            Some(hinstance),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                crate::log::warn(&format!("magnifier: host window failed: {e}"));
                let _ = MagUninitialize();
                return;
            }
        };
        // Layered host at full opacity; the ellipse region is
        // what makes the lens circular.
        let _ = SetLayeredWindowAttributes(host, COLORREF(0), 255, LWA_ALPHA);
        let region = CreateEllipticRgn(0, 0, lens, lens);
        let _ = SetWindowRgn(host, Some(region), true);

        let magnifier = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WC_MAGNIFIER,
            w!("MagnifierWindow"),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(MS_SHOWMAGNIFIEDCURSOR as u32),
            0,
            0,
            lens,
            lens,
            Some(host),
            None,
            Some(hinstance),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                crate::log::warn(&format!("magnifier: control failed: {e}"));
                let _ = DestroyWindow(host);
                let _ = MagUninitialize();
                return;
            }
        };
        // Never magnify ourselves (feedback loop).
        let mut filter = [host];
        let _ = MagSetWindowFilterList(magnifier, MW_FILTERMODE_EXCLUDE, 1, filter.as_mut_ptr());

        // Esc / right-click exit + wheel zoom. A click-through
        // window gets no input, so low-level hooks are the way;
        // they live only while the lens is open.
        let kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), Some(hinstance), 0)
            .unwrap_or_default();
        let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(hinstance), 0)
            .unwrap_or_default();

        // Hide the system cursor: the lens shows the magnified
        // cursor at its center instead (user: "cursor يبقى عدسة").
        let _ = MagShowSystemCursor(false);
        let _ = ShowWindow(host, SW_SHOWNOACTIVATE);

        let mut last_pos = (i32::MIN, i32::MIN);
        let mut last_zoom = 0;
        while !QUIT.load(Ordering::SeqCst) {
            // Pump messages so hooks and the magnifier control
            // stay alive; 8ms cadence only while open, and the
            // window only moves when the cursor actually did.
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let zoom_tenths = ZOOM_TENTHS.load(Ordering::SeqCst);
            if (pt.x, pt.y) != last_pos || zoom_tenths != last_zoom {
                last_pos = (pt.x, pt.y);
                last_zoom = zoom_tenths;
                let zoom = zoom_tenths as f32 / 10.0;
                let mut transform = MAGTRANSFORM::default();
                transform.v[0] = zoom;
                transform.v[4] = zoom;
                transform.v[8] = 1.0;
                let _ = MagSetWindowTransform(magnifier, &mut transform);
                // Source rect: the screen area under the lens,
                // centered on the cursor, lens/zoom across.
                let src = (lens as f32 / zoom) as i32;
                let source = RECT {
                    left: pt.x - src / 2,
                    top: pt.y - src / 2,
                    right: pt.x - src / 2 + src,
                    bottom: pt.y - src / 2 + src,
                };
                let _ = SetWindowPos(
                    host,
                    Some(HWND_TOPMOST),
                    pt.x - lens / 2,
                    pt.y - lens / 2,
                    lens,
                    lens,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
                let _ = MagSetWindowSource(magnifier, source);
                let _ = InvalidateRect(Some(magnifier), None, true);
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }

        let _ = MagShowSystemCursor(true);
        if !kb_hook.is_invalid() {
            let _ = UnhookWindowsHookEx(kb_hook);
        }
        if !mouse_hook.is_invalid() {
            let _ = UnhookWindowsHookEx(mouse_hook);
        }
        let _ = DestroyWindow(host);
        let _ = MagUninitialize();
    }
}
