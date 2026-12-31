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
//! animations), costs almost no CPU,
//! captures nothing when closed, and cannot feed back on
//! itself (the host is on the magnifier's exclude filter
//! list). The host is click-through (WS_EX_TRANSPARENT), so
//! he can keep clicking/presenting while the lens is up;
//! Esc or right-click exits (low-level hooks, since a
//! click-through window receives no input itself), and the
//! mouse wheel adjusts zoom 1.5x–4x (default 2x) while open.

/// What a lens input does (31 Dec 2026 user request):
/// right-click returns to the Pen instead of closing
/// everything; Esc exits fully; wheel zooms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LensEvent {
    Escape,
    RightClick,
    WheelUp,
    WheelDown,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LensAction {
    Exit,
    ReturnToPen,
    ZoomIn,
    ZoomOut,
}
pub fn lens_action(event: LensEvent) -> LensAction {
    match event {
        LensEvent::Escape => LensAction::Exit,
        LensEvent::RightClick => LensAction::ReturnToPen,
        LensEvent::WheelUp => LensAction::ZoomIn,
        LensEvent::WheelDown => LensAction::ZoomOut,
    }
}
/// Zoom in tenths, clamped 1.5x..=4.0x (pure, tested).
pub fn lens_zoom_step(current_tenths: i32, action: LensAction) -> i32 {
    match action {
        LensAction::ZoomIn => (current_tenths + 2).clamp(15, 40),
        LensAction::ZoomOut => (current_tenths - 2).clamp(15, 40),
        _ => current_tenths,
    }
}

#[cfg(test)]
mod lens_tests {
    use super::*;
    #[test]
    fn right_click_returns_to_pen_esc_exits() {
        assert_eq!(lens_action(LensEvent::RightClick), LensAction::ReturnToPen);
        assert_eq!(lens_action(LensEvent::Escape), LensAction::Exit);
    }
    #[test]
    fn zoom_clamps() {
        assert_eq!(lens_zoom_step(20, LensAction::ZoomIn), 22);
        assert_eq!(lens_zoom_step(40, LensAction::ZoomIn), 40);
        assert_eq!(lens_zoom_step(15, LensAction::ZoomOut), 15);
        assert_eq!(lens_zoom_step(20, LensAction::Exit), 20);
    }
}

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
    /// Right-click: close the lens and reopen the Pen
    /// (31 Dec 2026 user request — do not exit completely).
    static RETURN_TO_PEN: AtomicBool = AtomicBool::new(false);

    const LENS_LOGICAL: f32 = 200.0; // diameter, logical px

    pub fn open() {
        if LENS_OPEN.swap(true, Ordering::SeqCst) {
            // Pressing again closes (toggle, like the pen).
            QUIT.store(true, Ordering::SeqCst);
            return;
        }
        QUIT.store(false, Ordering::SeqCst);
        RETURN_TO_PEN.store(false, Ordering::SeqCst);
        ZOOM_TENTHS.store(20, Ordering::SeqCst);
        // Notch stays retracted while the lens is up.
        crate::state::set_screen_tool_active(true);
        std::thread::spawn(|| unsafe {
            let return_to_pen = run();
            LENS_OPEN.store(false, Ordering::SeqCst);
            if return_to_pen {
                // Pen keeps the notch hidden until it closes.
                crate::pen_overlay::open();
            } else {
                crate::state::set_screen_tool_active(false);
            }
        });
    }

    unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && (wparam.0 == WM_KEYDOWN as usize || wparam.0 == WM_SYSKEYDOWN as usize) {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if kb.vkCode == VK_ESCAPE.0 as u32
                && super::lens_action(super::LensEvent::Escape) == super::LensAction::Exit
            {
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
                    // Right-click returns to the Pen, it does
                    // not close everything (user request).
                    RETURN_TO_PEN.store(
                        super::lens_action(super::LensEvent::RightClick)
                            == super::LensAction::ReturnToPen,
                        Ordering::SeqCst,
                    );
                    QUIT.store(true, Ordering::SeqCst);
                    return LRESULT(1); // swallow the click
                }
                WM_MOUSEWHEEL => {
                    let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                    let delta = (ms.mouseData >> 16) as i16 as i32;
                    let action = super::lens_action(if delta > 0 {
                        super::LensEvent::WheelUp
                    } else {
                        super::LensEvent::WheelDown
                    });
                    ZOOM_TENTHS.store(
                        super::lens_zoom_step(ZOOM_TENTHS.load(Ordering::SeqCst), action),
                        Ordering::SeqCst,
                    );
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

    unsafe fn run() -> bool {
        if !MagInitialize().as_bool() {
            crate::log::warn("magnifier: MagInitialize failed");
            return false;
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
            return false;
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
                return false;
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
            // Deliberately NO MS_SHOWMAGNIFIEDCURSOR: that style
            // makes the control render a second, magnified copy
            // of the cursor inside the lens, so he saw two mice
            // moving (31 Dec 2026 retest). The single visible
            // cursor is the real system cursor, reshaped to a
            // magnifier glyph below, centered in the lens.
            WS_CHILD | WS_VISIBLE,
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
                return false;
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

        // The mouse itself becomes a magnifier (31 Dec 2026
        // user request). The lens host is click-through, so
        // WM_SETCURSOR never reaches us — the cursor shape is
        // whatever the app under the mouse sets. The only way
        // to make it a magnifier everywhere is SetSystemCursor
        // for the standard cursor ids while the lens is open,
        // restored with SPI_SETCURSORS on exit. It is the ONLY
        // cursor on screen: the control does not draw its own
        // magnified copy (see window style above).
        set_magnifier_system_cursor(scale);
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

        restore_system_cursors();
        if !kb_hook.is_invalid() {
            let _ = UnhookWindowsHookEx(kb_hook);
        }
        if !mouse_hook.is_invalid() {
            let _ = UnhookWindowsHookEx(mouse_hook);
        }
        let _ = DestroyWindow(host);
        let _ = MagUninitialize();
        RETURN_TO_PEN.swap(false, Ordering::SeqCst)
    }

    /// Draw a clean magnifier cursor (white ring + handle with
    /// dark outline, hotspot at the lens center) as a color
    /// cursor. 48px canvas, distance-based AA like the pen
    /// column icons.
    unsafe fn magnifier_cursor(scale: f32) -> HCURSOR {
        let size = (48.0 * scale).round().clamp(32.0, 96.0) as i32;
        let screen_dc = GetDC(None);
        let make_dib = |dc: HDC| -> (HBITMAP, *mut u8) {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            match CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bmp) => (bmp, bits as *mut u8),
                Err(_) => (HBITMAP::default(), std::ptr::null_mut()),
            }
        };
        let (color_bmp, color_bits) = make_dib(screen_dc);
        let (mask_bmp, mask_bits) = make_dib(screen_dc);
        let _ = ReleaseDC(None, screen_dc);
        if color_bits.is_null() || mask_bits.is_null() {
            return HCURSOR::default();
        }
        // Geometry in a 48-unit box: lens center (19,19) r=12,
        // handle to (36,36). Stroke ~4.5 units.
        let u = size as f32 / 48.0;
        let (cx, cy, r) = (19.0 * u, 19.0 * u, 12.0 * u);
        let handle_a = (cx + r * 0.72, cy + r * 0.72);
        let handle_b = (36.0 * u, 36.0 * u);
        let dist_seg = |px: f32, py: f32, a: (f32, f32), b: (f32, f32)| -> f32 {
            let (vx, vy) = (b.0 - a.0, b.1 - a.1);
            let t = (((px - a.0) * vx + (py - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
            (px - (a.0 + vx * t)).hypot(py - (a.1 + vy * t))
        };
        for y in 0..size {
            for x in 0..size {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let d_ring = ((px - cx).hypot(py - cy) - r).abs();
                let d = d_ring.min(dist_seg(px, py, handle_a, handle_b));
                // Dark outline pass slightly wider than white core.
                let outline = (2.9 * u + 0.5 - d).clamp(0.0, 1.0);
                let core = (1.9 * u + 0.5 - d).clamp(0.0, 1.0);
                let idx = ((y * size + x) * 4) as usize;
                let cpx = std::slice::from_raw_parts_mut(color_bits.add(idx), 4);
                let mpx = std::slice::from_raw_parts_mut(mask_bits.add(idx), 4);
                if outline > 0.0 {
                    // Premultiplied: white core over dark outline.
                    let a = outline;
                    let (mut rr, mut gg, mut bb) = (20.0f32, 20.0f32, 24.0f32);
                    if core > 0.0 {
                        rr = 20.0 + (245.0 - 20.0) * core;
                        gg = 20.0 + (245.0 - 20.0) * core;
                        bb = 24.0 + (245.0 - 24.0) * core;
                    }
                    cpx[0] = (bb * a) as u8;
                    cpx[1] = (gg * a) as u8;
                    cpx[2] = (rr * a) as u8;
                    cpx[3] = (255.0 * a) as u8;
                    mpx[3] = 0; // opaque where drawn (mask AND=0)
                } else {
                    cpx.copy_from_slice(&[0, 0, 0, 0]);
                    mpx.copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        let info = ICONINFO {
            fIcon: BOOL(0),
            xHotspot: cx as u32,
            yHotspot: cy as u32,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let cursor = CreateIconIndirect(&info)
            .map(|h| HCURSOR(h.0))
            .unwrap_or_default();
        let _ = DeleteObject(color_bmp.into());
        let _ = DeleteObject(mask_bmp.into());
        cursor
    }

    unsafe fn set_magnifier_system_cursor(scale: f32) {
        // Standard ids an app under the mouse might show.
        const IDS: [u32; 14] = [
            32512, // normal
            32513, // ibeam
            32514, // wait
            32515, // cross
            32516, // up
            32642, // size nwse
            32643, // size nesw
            32644, // size we
            32645, // size ns
            32646, // size all
            32648, // no
            32649, // hand
            32650, // app starting
            32651, // help
        ];
        for id in IDS {
            let cursor = magnifier_cursor(scale);
            if !cursor.is_invalid() {
                // SetSystemCursor takes ownership of the handle.
                let _ = SetSystemCursor(cursor, SYSTEM_CURSOR_ID(id));
            }
        }
    }

    unsafe fn restore_system_cursors() {
        let _ = SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
}
