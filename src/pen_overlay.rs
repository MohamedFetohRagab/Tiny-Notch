//! Full-screen pen overlay: draw on the user's actual screen.
//!
//! Why not an egui viewport (v2/v3 approach, broken on his PC):
//! a transparent egui/glow window is a Windows layered window, and
//! layered windows are click-through wherever pixel alpha is 0.
//! The canvas painted nothing, so every click passed through to the
//! desktop and no stroke ever started. The toolbar also sat at the
//! top-center, underneath the always-on-top notch pill, so its
//! color buttons never received clicks either.
//!
//! This overlay is a dedicated Win32 layered window instead:
//! - background pixels have alpha = 1 (invisible, but they DO
//!   receive mouse input, unlike alpha = 0)
//! - strokes are rasterized into a 32bpp DIB section, presented
//!   with UpdateLayeredWindow (per-pixel alpha)
//! - toolbar is a vertical column on the right edge of the
//!   screen (user request 31 Dec 2026, replacing the old
//!   top-center horizontal bar), inside the same window,
//!   hit-tested manually, so colors always switch
//! - Esc or the Close button exits; right-drag erases

/// Pen column icons v2 (31 Dec 2026: user called the first
/// hand-drawn set ugly). Geometry is Lucide's (24x24 grid,
/// 2-unit stroke, round caps/joins) expressed as polylines +
/// circle outlines, rasterized with distance-based
/// anti-aliasing in the overlay — same optical size and
/// stroke weight for every icon. Pure data so bounds are
/// unit-tested on Linux; the preview PNG is generated from
/// these exact coordinates.
pub mod pen_icons {
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Icon {
        Magnifier,
        Eraser,
        Trash,
        Close,
        Minus,
        Plus,
    }
    pub type Segment = [(f32, f32); 2];
    /// (segments, circles as (cx, cy, r)) in 24x24 space.
    pub fn paths(icon: Icon) -> (Vec<Segment>, Vec<(f32, f32, f32)>) {
        let seg = |a: (f32, f32), b: (f32, f32)| [a, b];
        match icon {
            // Lucide "search": circle + handle.
            Icon::Magnifier => (
                vec![seg((21.0, 21.0), (16.65, 16.65))],
                vec![(11.0, 11.0, 8.0)],
            ),
            // Lucide "eraser".
            Icon::Eraser => (
                vec![
                    seg((7.0, 21.0), (2.7, 16.7)),
                    seg((2.7, 16.7), (12.3, 7.1)),
                    seg((12.3, 7.1), (15.7, 7.1)),
                    seg((15.7, 7.1), (21.3, 12.7)),
                    seg((21.3, 12.7), (13.0, 21.0)),
                    seg((13.0, 21.0), (7.0, 21.0)),
                    seg((22.0, 21.0), (7.0, 21.0)),
                    seg((5.0, 11.0), (14.0, 20.0)),
                ],
                vec![],
            ),
            // Lucide "trash-2" (rounded bottom corners sampled).
            Icon::Trash => (
                vec![
                    seg((3.0, 6.0), (21.0, 6.0)),
                    seg((19.0, 6.0), (19.0, 19.0)),
                    seg((19.0, 19.0), (18.4, 20.4)),
                    seg((18.4, 20.4), (17.0, 21.0)),
                    seg((17.0, 21.0), (7.0, 21.0)),
                    seg((7.0, 21.0), (5.6, 20.4)),
                    seg((5.6, 20.4), (5.0, 19.0)),
                    seg((5.0, 19.0), (5.0, 6.0)),
                    seg((8.0, 6.0), (8.0, 4.0)),
                    seg((8.0, 4.0), (10.0, 2.0)),
                    seg((10.0, 2.0), (14.0, 2.0)),
                    seg((14.0, 2.0), (16.0, 4.0)),
                    seg((16.0, 4.0), (16.0, 6.0)),
                    seg((10.0, 11.0), (10.0, 17.0)),
                    seg((14.0, 11.0), (14.0, 17.0)),
                ],
                vec![],
            ),
            // Lucide "x".
            Icon::Close => (
                vec![seg((18.0, 6.0), (6.0, 18.0)), seg((6.0, 6.0), (18.0, 18.0))],
                vec![],
            ),
            Icon::Minus => (vec![seg((5.0, 12.0), (19.0, 12.0))], vec![]),
            Icon::Plus => (
                vec![
                    seg((5.0, 12.0), (19.0, 12.0)),
                    seg((12.0, 5.0), (12.0, 19.0)),
                ],
                vec![],
            ),
        }
    }
    /// Stroke width in 24-grid units (Lucide default).
    pub const STROKE: f32 = 2.0;

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn all_icons_fit_the_24_grid() {
            for icon in [
                Icon::Magnifier,
                Icon::Eraser,
                Icon::Trash,
                Icon::Close,
                Icon::Minus,
                Icon::Plus,
            ] {
                let (segs, circles) = paths(icon);
                assert!(!segs.is_empty() || !circles.is_empty());
                for s in &segs {
                    for (x, y) in s {
                        assert!(
                            (0.0..=24.0).contains(x) && (0.0..=24.0).contains(y),
                            "{icon:?} {x} {y}"
                        );
                    }
                }
                for (cx, cy, r) in circles {
                    assert!(cx - r >= 0.0 && cy - r >= 0.0 && cx + r <= 24.0 && cy + r <= 24.0);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn open() {}

#[cfg(windows)]
pub use imp::open;

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    static PEN_OPEN: AtomicBool = AtomicBool::new(false);
    /// Set when the toolbar magnifier icon is clicked: the pen
    /// overlay closes first, then the lens opens (31 Dec 2026,
    /// user: magnifier lives in the pen column, not as its own
    /// page/button). Two overlays must never be up together —
    /// both claim Esc/right-click, and the pen window would
    /// swallow the clicks the click-through lens relies on.
    static OPEN_LENS_AFTER_CLOSE: AtomicBool = AtomicBool::new(false);
    /// Last color + tool sizes persist across overlay opens and
    /// app restarts via config::PenState (pen-state.json, atomic
    /// save). Eraser mode itself is NOT restored: reopening the
    /// pen starts drawing in the remembered color.
    fn save_state(pen: &Pen) {
        crate::config::PenState {
            color: pen.color,
            width: pen.width,
            eraser_size: pen.eraser_size,
        }
        .save();
    }

    const COLORS: [(u8, u8, u8); 6] = [
        (220, 38, 38), // clear normal red first (user 28 Dec), not pink
        (56, 189, 248),
        (74, 222, 128),
        (250, 204, 21),
        (255, 255, 255),
        (20, 20, 20),
    ];

    #[derive(Clone, Copy, PartialEq)]
    enum Action {
        Color(usize),
        Thinner,
        Thicker,
        Magnifier,
        Eraser,
        Clear,
        Close,
    }

    struct Pen {
        hwnd: HWND,
        dc: HDC,
        bitmap: HBITMAP,
        old_bitmap: HGDIOBJ,
        bits: *mut u8,
        w: i32,
        h: i32,
        scale: f32,
        toolbar: RECT,
        buttons: Vec<(RECT, Action)>,
        color: usize,
        width: f32,
        /// Eraser diameter in logical px (v16): starts at 100,
        /// adjustable with +/- while eraser is active, remembered
        /// separately from the pen width.
        eraser_size: f32,
        eraser: bool,
        drawing: bool,
        erase_drag: bool,
        last: (i32, i32),
        hover: Option<Action>,
        /// Dashed-circle eraser cursor (v9): shows the exact
        /// erase footprint. Cached per diameter.
        eraser_cursor: HCURSOR,
        eraser_cursor_diam: i32,
    }

    pub fn open() {
        if PEN_OPEN.swap(true, Ordering::SeqCst) {
            return; // already open
        }
        std::thread::spawn(|| unsafe {
            run();
            PEN_OPEN.store(false, Ordering::SeqCst);
        });
    }

    unsafe fn run() {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        let Ok(hmodule) = GetModuleHandleW(None) else {
            return;
        };
        let hinstance: HINSTANCE = hmodule.into();
        let class_name = w!("TinyNotchPen");
        let cursor = LoadCursorW(None, IDC_CROSS).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            lpszClassName: class_name,
            hCursor: cursor,
            ..Default::default()
        };
        // May already be registered from a previous open; that's fine.
        let _ = RegisterClassW(&wc);

        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        let screen_dc = GetDC(None);
        let dpi = GetDeviceCaps(Some(screen_dc), LOGPIXELSX) as f32;
        let scale = if dpi > 0.0 {
            (dpi / 96.0).clamp(1.0, 2.5)
        } else {
            1.0
        };

        // 32bpp top-down DIB section we rasterize into.
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(bitmap) =
            CreateDIBSection(Some(screen_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = ReleaseDC(None, screen_dc);
            return;
        };
        let dc = CreateCompatibleDC(Some(screen_dc));
        let old_bitmap = SelectObject(dc, bitmap.into());
        let _ = ReleaseDC(None, screen_dc);

        // Vertical toolbar on the right edge, vertically centered
        // (31 Dec 2026: user drew it mid-right, tall and narrow).
        // Height = padding + 6 colors + divider + -/value/+ +
        // Magnifier/Eraser/Clear/Close icons, matching
        // layout_buttons below.
        // 56 wide (31 Dec 2026): icon buttons instead of text
        // pills, so the whole column is one uniform narrow width.
        let toolbar_w = (56.0 * scale) as i32;
        let toolbar_h = (570.0 * scale) as i32;
        let margin = (16.0 * scale) as i32;
        let top = ((h - toolbar_h) / 2).max(0);
        let toolbar = RECT {
            left: w - margin - toolbar_w,
            top,
            right: w - margin,
            bottom: top + toolbar_h,
        };

        let saved = crate::config::PenState::load();
        let pen = Box::new(Pen {
            hwnd: HWND::default(),
            dc,
            bitmap,
            old_bitmap,
            bits: bits as *mut u8,
            w,
            h,
            scale,
            toolbar,
            buttons: Vec::new(),
            color: saved.color.min(COLORS.len() - 1),
            width: saved.width.clamp(1.0, 16.0),
            eraser_size: saved.eraser_size.clamp(20.0, 200.0),
            eraser: false,
            drawing: false,
            erase_drag: false,
            last: (0, 0),
            hover: None,
            eraser_cursor: HCURSOR::default(),
            eraser_cursor_diam: 0,
        });
        let pen_ptr = Box::into_raw(pen);

        let hwnd = match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            w!("Tiny Pen"),
            WS_POPUP,
            0,
            0,
            w,
            h,
            None,
            None,
            Some(hinstance),
            Some(pen_ptr as *const core::ffi::c_void),
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => {
                cleanup(pen_ptr);
                return;
            }
        };
        (*pen_ptr).hwnd = hwnd;
        layout_buttons(&mut *pen_ptr);
        clear_canvas(&mut *pen_ptr);
        present(&*pen_ptr);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        cleanup(pen_ptr);
        if OPEN_LENS_AFTER_CLOSE.swap(false, Ordering::SeqCst) {
            crate::magnifier_overlay::open();
        }
    }

    unsafe fn cleanup(pen_ptr: *mut Pen) {
        let pen = Box::from_raw(pen_ptr);
        if !pen.eraser_cursor.is_invalid() {
            let _ = DestroyCursor(pen.eraser_cursor);
        }
        SelectObject(pen.dc, pen.old_bitmap);
        let _ = DeleteObject(pen.bitmap.into());
        let _ = DeleteDC(pen.dc);
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let pen_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Pen;
        match msg {
            WM_CREATE => {
                let create = lparam.0 as *const CREATESTRUCTW;
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*create).lpCreateParams as isize);
                LRESULT(0)
            }
            WM_SETCURSOR => {
                // Hand/pointer over toolbar buttons (colors, +/-,
                // eraser, clear, close), crosshair over the canvas.
                if !pen_ptr.is_null() {
                    let pen = &mut *pen_ptr;
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let _ = ScreenToClient(hwnd, &mut pt);
                    apply_cursor(pen, pt.x, pt.y);
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN => {
                if wparam.0 == VK_ESCAPE.0 as usize {
                    let _ = DestroyWindow(hwnd);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                if pen_ptr.is_null() {
                    return LRESULT(0);
                }
                let pen = &mut *pen_ptr;
                let (x, y) = mouse_xy(lparam);
                if msg == WM_LBUTTONDOWN {
                    if let Some(action) = hit_button(pen, x, y) {
                        match action {
                            Action::Color(i) => {
                                pen.color = i;
                                pen.eraser = false;
                                save_state(pen);
                            }
                            // Contextual size control (v16): +/- adjusts
                            // the ACTIVE tool. Eraser steps 10px from
                            // its 100px start; pen steps 1px. Sizes are
                            // remembered separately.
                            Action::Thinner => {
                                if pen.eraser {
                                    pen.eraser_size = (pen.eraser_size - 10.0).max(20.0);
                                } else {
                                    pen.width = (pen.width - 1.0).max(1.0);
                                }
                                save_state(pen);
                            }
                            Action::Thicker => {
                                if pen.eraser {
                                    pen.eraser_size = (pen.eraser_size + 10.0).min(200.0);
                                } else {
                                    pen.width = (pen.width + 1.0).min(16.0);
                                }
                                save_state(pen);
                            }
                            Action::Magnifier => {
                                OPEN_LENS_AFTER_CLOSE.store(true, Ordering::SeqCst);
                                let _ = DestroyWindow(hwnd);
                                return LRESULT(0);
                            }
                            Action::Eraser => pen.eraser = !pen.eraser,
                            Action::Clear => clear_canvas(pen),
                            Action::Close => {
                                let _ = DestroyWindow(hwnd);
                                return LRESULT(0);
                            }
                        }
                        draw_toolbar(pen);
                        if action == Action::Clear {
                            present(pen);
                        } else {
                            let t = pen.toolbar;
                            present_dirty(pen, t);
                        }
                        return LRESULT(0);
                    }
                }
                // Start a stroke (right button = temporary eraser).
                pen.drawing = true;
                pen.erase_drag = msg == WM_RBUTTONDOWN;
                pen.last = (x, y);
                apply_cursor(pen, x, y);
                SetCapture(hwnd);
                stamp(pen, x, y);
                let r = stroke_radius(pen) as i32 + 3;
                present_dirty(
                    pen,
                    RECT {
                        left: x - r,
                        top: y - r,
                        right: x + r,
                        bottom: y + r,
                    },
                );
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if pen_ptr.is_null() {
                    return LRESULT(0);
                }
                let pen = &mut *pen_ptr;
                let (mut x, mut y) = mouse_xy(lparam);
                if !pen.drawing {
                    let hit = hit_button(pen, x, y);
                    if hit != pen.hover {
                        pen.hover = hit;
                        draw_toolbar(pen);
                        let t = pen.toolbar;
                        present_dirty(pen, t);
                    }
                    apply_cursor(pen, x, y);
                    return LRESULT(0);
                }
                // Coalesce queued moves: draw straight to the newest
                // point so the stroke/eraser never lags the mouse.
                let mut msg2 = MSG::default();
                while PeekMessageW(&mut msg2, Some(hwnd), WM_MOUSEMOVE, WM_MOUSEMOVE, PM_REMOVE)
                    .as_bool()
                {
                    let (nx, ny) = mouse_xy(msg2.lParam);
                    x = nx;
                    y = ny;
                }
                apply_cursor(pen, x, y);
                let from = pen.last;
                segment(pen, from, (x, y));
                pen.last = (x, y);
                // If the stroke/eraser crossed the toolbar, repaint
                // it once per segment (v7 redrew it per stamp — the
                // huge eraser delay).
                let r = stroke_radius(pen) as i32 + 3;
                let dirty = RECT {
                    left: from.0.min(x) - r,
                    top: from.1.min(y) - r,
                    right: from.0.max(x) + r,
                    bottom: from.1.max(y) + r,
                };
                if rects_overlap(dirty, pen.toolbar) {
                    draw_toolbar(pen);
                    present_dirty(pen, union_rect(dirty, pen.toolbar));
                } else {
                    present_dirty(pen, dirty);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if !pen_ptr.is_null() {
                    (*pen_ptr).drawing = false;
                    (*pen_ptr).erase_drag = false;
                }
                let _ = ReleaseCapture();
                LRESULT(0)
            }
            WM_PAINT => {
                if !pen_ptr.is_null() {
                    present(&*pen_ptr);
                }
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    /// Dashed circle cursor = exact eraser footprint (v9 user
    /// request: "دايرة وال border متاعها dashed ... انا بمسح ايه").
    /// Monochrome cursor with invert pixels (AND=1,XOR=1) so the
    /// dashed ring is visible over any background; hotspot is
    /// the circle center. Diameter matches the erase stamp.
    unsafe fn eraser_cursor(pen: &mut Pen) -> HCURSOR {
        let diam = eraser_diameter(pen).round().clamp(12.0, 256.0) as i32;
        if diam == pen.eraser_cursor_diam && !pen.eraser_cursor.is_invalid() {
            return pen.eraser_cursor;
        }
        if !pen.eraser_cursor.is_invalid() {
            let _ = DestroyCursor(pen.eraser_cursor);
            pen.eraser_cursor = HCURSOR::default();
        }
        let stride = ((diam + 7) / 8) as usize;
        let and_mask = vec![0xFFu8; stride * diam as usize];
        let mut xor_mask = vec![0u8; stride * diam as usize];
        let c = diam as f32 / 2.0;
        let r = c - 1.5;
        for y in 0..diam {
            for x in 0..diam {
                let dx = x as f32 + 0.5 - c;
                let dy = y as f32 + 0.5 - c;
                let d = dx.hypot(dy);
                let on_ring = (d - r).abs() <= 1.0;
                // 16 dashes around the circle.
                let ang = dy.atan2(dx);
                let dash = ((ang / std::f32::consts::PI * 8.0).floor() as i32).rem_euclid(2) == 0;
                let center_dot = d <= 1.2;
                if (on_ring && dash) || center_dot {
                    let idx = y as usize * stride + (x / 8) as usize;
                    xor_mask[idx] |= 0x80 >> (x % 8); // AND stays 1 => invert
                }
            }
        }
        let cursor = CreateCursor(
            None,
            diam / 2,
            diam / 2,
            diam,
            diam,
            and_mask.as_ptr() as *const core::ffi::c_void,
            xor_mask.as_ptr() as *const core::ffi::c_void,
        )
        .unwrap_or_default();
        pen.eraser_cursor = cursor;
        pen.eraser_cursor_diam = diam;
        cursor
    }

    /// Hand over toolbar, dashed eraser circle in eraser mode /
    /// right-drag erase, crosshair otherwise.
    unsafe fn apply_cursor(pen: &mut Pen, x: i32, y: i32) {
        if hit_button(pen, x, y).is_some() {
            if let Ok(cursor) = LoadCursorW(None, IDC_HAND) {
                SetCursor(Some(cursor));
            }
        } else if pen.eraser || pen.erase_drag {
            let cursor = eraser_cursor(pen);
            if !cursor.is_invalid() {
                SetCursor(Some(cursor));
            }
        } else if let Ok(cursor) = LoadCursorW(None, IDC_CROSS) {
            SetCursor(Some(cursor));
        }
    }

    fn mouse_xy(lparam: LPARAM) -> (i32, i32) {
        let v = lparam.0 as u32;
        ((v & 0xffff) as i16 as i32, (v >> 16) as i16 as i32)
    }

    fn hit_button(pen: &Pen, x: i32, y: i32) -> Option<Action> {
        pen.buttons
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|(_, a)| *a)
    }

    unsafe fn layout_buttons(pen: &mut Pen) {
        // Vertical column (31 Dec 2026): same controls as the old
        // horizontal bar, stacked top-to-bottom on the right edge:
        // colors, divider, -, size value, +, Magnifier, Eraser,
        // Clear, Close.
        let s = pen.scale;
        let t = pen.toolbar;
        let cx = (t.left + t.right) / 2;
        let mut y = t.top + (14.0 * s) as i32;
        let mut buttons = Vec::new();
        // Color swatches.
        for i in 0..COLORS.len() {
            let d = (34.0 * s) as i32;
            buttons.push((
                RECT {
                    left: cx - d / 2,
                    top: y,
                    right: cx + d / 2,
                    bottom: y + d,
                },
                Action::Color(i),
            ));
            y += d + (4.0 * s) as i32;
        }
        y += (14.0 * s) as i32; // divider gap
        let push = |buttons: &mut Vec<(RECT, Action)>, y: &mut i32, w: f32, h: f32, a: Action| {
            let bw = (w * s) as i32;
            let bh = (h * s) as i32;
            buttons.push((
                RECT {
                    left: cx - bw / 2,
                    top: *y,
                    right: cx + bw / 2,
                    bottom: *y + bh,
                },
                a,
            ));
            *y += bh + (6.0 * s) as i32;
        };
        push(&mut buttons, &mut y, 40.0, 34.0, Action::Thinner);
        // Size value sits between - and + (drawn, not a button).
        y += (46.0 * s) as i32; // value slot (eraser shows 100)
        push(&mut buttons, &mut y, 40.0, 34.0, Action::Thicker);
        y += (4.0 * s) as i32;
        // Icon buttons (31 Dec 2026), same 40px column width as
        // +/- above: magnifier, eraser, trash (clear), X (close).
        push(&mut buttons, &mut y, 40.0, 38.0, Action::Magnifier);
        push(&mut buttons, &mut y, 40.0, 38.0, Action::Eraser);
        push(&mut buttons, &mut y, 40.0, 38.0, Action::Clear);
        push(&mut buttons, &mut y, 40.0, 38.0, Action::Close);
        pen.buttons = buttons;
    }

    // ---- software rasterizer into the DIB (premultiplied BGRA) ----

    unsafe fn put(pen: &mut Pen, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
        if x < 0 || y < 0 || x >= pen.w || y >= pen.h {
            return;
        }
        let idx = ((y * pen.w + x) * 4) as usize;
        let px = std::slice::from_raw_parts_mut(pen.bits.add(idx), 4);
        // Source-over with premultiplied source.
        let inv = 255 - a as u32;
        px[0] = ((b as u32 * a as u32) / 255 + (px[0] as u32 * inv) / 255) as u8;
        px[1] = ((g as u32 * a as u32) / 255 + (px[1] as u32 * inv) / 255) as u8;
        px[2] = ((r as u32 * a as u32) / 255 + (px[2] as u32 * inv) / 255) as u8;
        px[3] = (a as u32 + (px[3] as u32 * inv) / 255) as u8;
    }

    /// Anti-aliased disc: edge pixels get coverage alpha.
    unsafe fn fill_circle(pen: &mut Pen, cx: i32, cy: i32, radius: f32, c: (u8, u8, u8), a: u8) {
        let r = radius.ceil() as i32 + 1;
        for y in (cy - r)..=(cy + r) {
            for x in (cx - r)..=(cx + r) {
                let d = ((x - cx) as f32).hypot((y - cy) as f32);
                let coverage = (radius + 0.5 - d).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    put(pen, x, y, c.0, c.1, c.2, (a as f32 * coverage) as u8);
                }
            }
        }
    }

    /// v16: eraser diameter = its own remembered size (starts at
    /// 100 logical px, +/- in eraser mode adjusts it in 10px steps,
    /// 20..=200), independent of pen width. Dashed cursor uses the
    /// same value, so it matches the erase footprint exactly.
    fn eraser_diameter(pen: &Pen) -> f32 {
        pen.eraser_size.clamp(20.0, 200.0) * pen.scale
    }
    fn stroke_radius(pen: &Pen) -> f32 {
        if pen.eraser || pen.erase_drag {
            eraser_diameter(pen) / 2.0
        } else {
            (pen.width * pen.scale / 2.0).max(1.0)
        }
    }

    fn rects_overlap(a: RECT, b: RECT) -> bool {
        a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
    }
    fn union_rect(a: RECT, b: RECT) -> RECT {
        RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }
    }

    unsafe fn ring(pen: &mut Pen, cx: i32, cy: i32, radius: f32, c: (u8, u8, u8), a: u8) {
        ring_w(pen, cx, cy, radius, 1.2, c, a)
    }

    unsafe fn ring_w(
        pen: &mut Pen,
        cx: i32,
        cy: i32,
        radius: f32,
        half_thickness: f32,
        c: (u8, u8, u8),
        a: u8,
    ) {
        let r = radius.ceil() as i32 + 2;
        for y in (cy - r)..=(cy + r) {
            for x in (cx - r)..=(cx + r) {
                let d = ((x - cx) as f32).hypot((y - cy) as f32);
                let coverage = (half_thickness + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    put(pen, x, y, c.0, c.1, c.2, (a as f32 * coverage) as u8);
                }
            }
        }
    }

    unsafe fn fill_rounded(pen: &mut Pen, rect: RECT, radius: f32, c: (u8, u8, u8), a: u8) {
        for y in rect.top..rect.bottom {
            for x in rect.left..rect.right {
                let dx = (rect.left as f32 + radius - x as f32)
                    .max(x as f32 - (rect.right as f32 - radius))
                    .max(0.0);
                let dy = (rect.top as f32 + radius - y as f32)
                    .max(y as f32 - (rect.bottom as f32 - radius))
                    .max(0.0);
                if dx.hypot(dy) <= radius {
                    put(pen, x, y, c.0, c.1, c.2, a);
                }
            }
        }
    }

    unsafe fn clear_canvas(pen: &mut Pen) {
        // Alpha = 1 everywhere: invisible, but receives clicks
        // (alpha = 0 would be click-through on a layered window).
        let total = (pen.w * pen.h * 4) as usize;
        let px = std::slice::from_raw_parts_mut(pen.bits, total);
        for chunk in px.as_chunks_mut::<4>().0 {
            chunk[0] = 0;
            chunk[1] = 0;
            chunk[2] = 0;
            chunk[3] = 1;
        }
        draw_toolbar(pen);
    }

    unsafe fn stamp(pen: &mut Pen, x: i32, y: i32) {
        if pen.eraser || pen.erase_drag {
            // Erase back to the alpha=1 background.
            let radius = eraser_diameter(pen) / 2.0;
            let r = radius.ceil() as i32;
            for yy in (y - r)..=(y + r) {
                for xx in (x - r)..=(x + r) {
                    if ((xx - x) as f32).hypot((yy - y) as f32) <= radius
                        && xx >= 0
                        && yy >= 0
                        && xx < pen.w
                        && yy < pen.h
                    {
                        let idx = ((yy * pen.w + xx) * 4) as usize;
                        let px = std::slice::from_raw_parts_mut(pen.bits.add(idx), 4);
                        px.copy_from_slice(&[0, 0, 0, 1]);
                    }
                }
            }
            // Toolbar repaint happens once per segment in the
            // caller if the eraser crossed it — never per stamp.
        } else {
            let c = COLORS[pen.color];
            fill_circle(pen, x, y, (pen.width * pen.scale / 2.0).max(1.0), c, 255);
        }
    }

    unsafe fn segment(pen: &mut Pen, from: (i32, i32), to: (i32, i32)) {
        let dist = ((to.0 - from.0) as f32).hypot((to.1 - from.1) as f32);
        let spacing = (stroke_radius(pen) * 0.4).max(1.0);
        let steps = (dist / spacing).ceil().max(1.0) as i32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = (from.0 as f32 + (to.0 - from.0) as f32 * t).round() as i32;
            let y = (from.1 as f32 + (to.1 - from.1) as f32 * t).round() as i32;
            stamp(pen, x, y);
        }
    }

    unsafe fn draw_toolbar(pen: &mut Pen) {
        let s = pen.scale;
        let t = pen.toolbar;
        // Soft border + dark rounded bar.
        let outer = RECT {
            left: t.left - 1,
            top: t.top - 1,
            right: t.right + 1,
            bottom: t.bottom + 1,
        };
        fill_rounded(pen, outer, 18.0 * s, (255, 255, 255), 46);
        fill_rounded(pen, t, 17.0 * s, (16, 16, 20), 244);

        let font = CreateFontW(
            -(14.0 * s) as i32,
            0,
            0,
            0,
            600, // semibold
            0,
            0,
            0,
            FONT_CHARSET(1), // DEFAULT_CHARSET
            FONT_OUTPUT_PRECISION(0),
            FONT_CLIP_PRECISION(0),
            FONT_QUALITY(0),
            0,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(pen.dc, font.into());
        SetBkMode(pen.dc, TRANSPARENT);
        SetTextColor(pen.dc, COLORREF(0x00F5F5F5));

        // Color dots, +/- symbols, and simple drawn icons for
        // Eraser/Clear/Close (31 Dec 2026: icons keep the column
        // one uniform narrow width; no text pills, no tooltips in
        // this hand-drawn overlay, so icons are self-evident).
        for (rect, action) in pen.buttons.clone() {
            let cx = (rect.left + rect.right) / 2;
            let cy = (rect.top + rect.bottom) / 2;
            let hovered = pen.hover == Some(action);
            match action {
                Action::Color(i) => {
                    let selected = pen.color == i && !pen.eraser;
                    let dot_r = if selected { 12.5 * s } else { 11.0 * s };
                    if hovered && !selected {
                        ring_w(pen, cx, cy, 15.0 * s, 1.0, (255, 255, 255), 110);
                    }
                    fill_circle(pen, cx, cy, dot_r, COLORS[i], 255);
                    if i == 5 {
                        ring(pen, cx, cy, dot_r, (255, 255, 255), 130);
                    }
                    if selected {
                        // Clear selected ring, clear of the dot.
                        ring_w(pen, cx, cy, 15.5 * s, 1.1, (255, 255, 255), 255);
                    }
                }
                Action::Magnifier | Action::Eraser | Action::Clear | Action::Close => {
                    // Icon button; active eraser = filled accent,
                    // hover brightens the rest.
                    let active = action == Action::Eraser && pen.eraser;
                    if active {
                        fill_rounded(pen, rect, 12.0 * s, (56, 189, 248), 255);
                    } else {
                        let a = if hovered { 58 } else { 30 };
                        fill_rounded(pen, rect, 12.0 * s, (255, 255, 255), a);
                    }
                    let ink = if active {
                        (16, 16, 20)
                    } else {
                        (245, 245, 245)
                    };
                    let icon = match action {
                        Action::Magnifier => super::pen_icons::Icon::Magnifier,
                        Action::Eraser => super::pen_icons::Icon::Eraser,
                        Action::Clear => super::pen_icons::Icon::Trash,
                        _ => super::pen_icons::Icon::Close,
                    };
                    draw_icon(pen, cx, cy, s, ink, icon);
                }
                _ => {
                    // +/- symbol button; hover brightens.
                    let a = if hovered { 58 } else { 30 };
                    fill_rounded(pen, rect, 12.0 * s, (255, 255, 255), a);
                    let icon = if action == Action::Thinner {
                        super::pen_icons::Icon::Minus
                    } else {
                        super::pen_icons::Icon::Plus
                    };
                    draw_icon(pen, cx, cy, s, (245, 245, 245), icon);
                }
            }
        }
        // Divider between colors and tools (horizontal now).
        if pen.buttons.len() >= 7 {
            let dy = pen.buttons[5].0.bottom + (9.0 * s) as i32;
            let t = pen.toolbar;
            for x in (t.left + (14.0 * s) as i32)..(t.right - (14.0 * s) as i32) {
                put(pen, x, dy, 255, 255, 255, 36);
            }
        }
        // Size value between - (above) and + (below).
        if pen.buttons.len() >= 8 {
            let minus = pen.buttons[6].0;
            let plus = pen.buttons[7].0;
            let rect = RECT {
                left: pen.toolbar.left,
                top: minus.bottom,
                right: pen.toolbar.right,
                bottom: plus.top,
            };
            // Contextual value: eraser mode shows eraser diameter
            // (starts 100), pen mode shows pen width. Preview dot /
            // ring above the number matches the active tool.
            let cx = (rect.left + rect.right) / 2;
            if pen.eraser {
                ring_w(
                    pen,
                    cx,
                    rect.top + (11.0 * s) as i32,
                    (pen.eraser_size * s / 2.0).clamp(2.0, 7.0),
                    1.0,
                    (255, 255, 255),
                    220,
                );
            } else {
                fill_circle(
                    pen,
                    cx,
                    rect.top + (11.0 * s) as i32,
                    (pen.width * s / 2.0).clamp(1.5, 7.0),
                    COLORS[pen.color],
                    255,
                );
            }
            let num_rect = RECT {
                top: rect.top + (14.0 * s) as i32,
                ..rect
            };
            let value = if pen.eraser {
                pen.eraser_size as i32
            } else {
                pen.width as i32
            };
            draw_text(pen, num_rect, &format!("{}", value));
        }
        SelectObject(pen.dc, old_font);
        let _ = DeleteObject(font.into());

        // GDI text can zero the alpha byte; restore toolbar alpha so
        // the bar stays opaque and clickable.
        for y in t.top..t.bottom {
            for x in t.left..t.right {
                if x < 0 || y < 0 || x >= pen.w || y >= pen.h {
                    continue;
                }
                let idx = ((y * pen.w + x) * 4) as usize;
                let px = std::slice::from_raw_parts_mut(pen.bits.add(idx), 4);
                if px[3] < 200 && (px[0] > 0 || px[1] > 0 || px[2] > 0) {
                    let a = 244u32;
                    px[0] = (px[0] as u32 * a / 255) as u8;
                    px[1] = (px[1] as u32 * a / 255) as u8;
                    px[2] = (px[2] as u32 * a / 255) as u8;
                    px[3] = a as u8;
                }
            }
        }
    }

    /// Rasterize a pen_icons path with distance-based AA:
    /// every pixel's coverage comes from its distance to the
    /// nearest segment/circle, giving clean round caps and
    /// joins at any DPI — the v1 stamp-along-line icons were
    /// the ugly ones the user rejected.
    unsafe fn draw_icon(
        pen: &mut Pen,
        cx: i32,
        cy: i32,
        s: f32,
        ink: (u8, u8, u8),
        icon: super::pen_icons::Icon,
    ) {
        let box_px = 22.0 * s; // icon box, logical px
        let unit = box_px / 24.0;
        let origin = (cx as f32 - box_px / 2.0, cy as f32 - box_px / 2.0);
        let half_stroke = super::pen_icons::STROKE * unit / 2.0;
        let (segs, circles) = super::pen_icons::paths(icon);
        let map = |p: (f32, f32)| (origin.0 + p.0 * unit, origin.1 + p.1 * unit);
        let segs: Vec<[(f32, f32); 2]> = segs.iter().map(|sg| [map(sg[0]), map(sg[1])]).collect();
        let circles: Vec<(f32, f32, f32)> = circles
            .iter()
            .map(|&(x, y, r)| {
                let c = map((x, y));
                (c.0, c.1, r * unit)
            })
            .collect();
        let dist_seg = |px: f32, py: f32, a: (f32, f32), b: (f32, f32)| -> f32 {
            let (vx, vy) = (b.0 - a.0, b.1 - a.1);
            let len2 = vx * vx + vy * vy;
            let t = if len2 > 0.0 {
                (((px - a.0) * vx + (py - a.1) * vy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (px - (a.0 + vx * t)).hypot(py - (a.1 + vy * t))
        };
        let pad = half_stroke + 1.5;
        let x0 = (origin.0 - pad).floor() as i32;
        let x1 = (origin.0 + box_px + pad).ceil() as i32;
        let y0 = (origin.1 - pad).floor() as i32;
        let y1 = (origin.1 + box_px + pad).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut d = f32::MAX;
                for sg in &segs {
                    d = d.min(dist_seg(px, py, sg[0], sg[1]));
                }
                for &(ccx, ccy, r) in &circles {
                    d = d.min(((px - ccx).hypot(py - ccy) - r).abs());
                }
                let coverage = (half_stroke + 0.5 - d).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    put(pen, x, y, ink.0, ink.1, ink.2, (255.0 * coverage) as u8);
                }
            }
        }
    }

    unsafe fn draw_text(pen: &mut Pen, rect: RECT, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(pen.dc, &wide, &mut size);
        let x = (rect.left + rect.right - size.cx) / 2;
        let y = (rect.top + rect.bottom - size.cy) / 2;
        let _ = TextOutW(pen.dc, x, y, &wide);
    }

    unsafe fn present(pen: &Pen) {
        let dst = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: pen.w,
            cy: pen.h,
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = UpdateLayeredWindow(
            pen.hwnd,
            None,
            Some(&dst),
            Some(&size),
            Some(pen.dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
    }

    /// Present only the dirty rect (stroke segment / eraser /
    /// toolbar). Full-screen UpdateLayeredWindow on every mouse
    /// move was the other half of the eraser lag.
    unsafe fn present_dirty(pen: &Pen, dirty: RECT) {
        let dirty = RECT {
            left: dirty.left.clamp(0, pen.w),
            top: dirty.top.clamp(0, pen.h),
            right: dirty.right.clamp(0, pen.w),
            bottom: dirty.bottom.clamp(0, pen.h),
        };
        if dirty.right <= dirty.left || dirty.bottom <= dirty.top {
            return;
        }
        let dst = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: pen.w,
            cy: pen.h,
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: HDC::default(),
            pptDst: &dst,
            psize: &size,
            hdcSrc: pen.dc,
            pptSrc: &src,
            crKey: COLORREF(0),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &dirty,
        };
        if !UpdateLayeredWindowIndirect(pen.hwnd, &info).as_bool() {
            present(pen);
        }
    }
}
