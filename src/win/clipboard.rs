//! Clipboard history thread. Two sources, merged:
//!
//! 1. Capture (always works): a message-only window registered
//!    with AddClipboardFormatListener gets WM_CLIPBOARDUPDATE
//!    on EVERY copy anywhere in Windows. We read the offered
//!    formats directly (CF_UNICODETEXT, CF_HDROP files, PNG /
//!    CF_DIB image, HTML Format, Rich Text Format) and keep a
//!    persisted history (clipboard-history.json). Picking an
//!    item sets the real Windows clipboard with those formats,
//!    so Windows records it in Win+V too — copies sync both
//!    ways in practice.
//! 2. WinRT history (when Windows allows it): the same store
//!    Win+V shows, so pre-existing items appear and delete /
//!    clear act on Windows' list. On the user's PC this API
//!    returns AccessDenied for unpackaged apps (31 Dec 2026
//!    test: Win+V on and working, Brim read nothing) — that
//!    is exactly why source 1 exists. When denied we say so
//!    honestly: older Win+V items can't be imported, but
//!    everything copied from now on is recorded.
//!
//! The pin stays Brim-local (config::ClipboardPins).
//! Disabled page = no background work: listener unregistered,
//! no capture while disabled (copies made while disabled are
//! only seen if WinRT history is allowed).
#![allow(unused_imports)]
#[cfg(windows)]
use super::common::*;
use crate::state::*;
use std::sync::mpsc::{Receiver, Sender};
#[cfg(windows)]
use std::time::Duration;

const MAX_ITEMS: usize = 25;
const MAX_PREVIEW_CHARS: usize = 600;

#[cfg(windows)]
static CLIP_UPDATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
unsafe extern "system" fn listener_wndproc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::*;
    if msg == WM_CLIPBOARDUPDATE {
        CLIP_UPDATE.store(true, std::sync::atomic::Ordering::Relaxed);
        return windows::Win32::Foundation::LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn spawn_clipboard(tx: Sender<ClipState>, rx: Receiver<ClipCmd>) {
    std::thread::spawn(move || {
        ro_init_mta();
        use std::collections::HashMap;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use windows::ApplicationModel::DataTransfer::*;
        use windows::Foundation::EventHandler;
        use windows::Win32::Foundation::*;
        use windows::Win32::System::DataExchange::*;
        use windows::Win32::UI::WindowsAndMessaging::*;

        let changed = Arc::new(AtomicBool::new(false));
        let mut enabled = false;
        let mut tokens: Vec<i64> = Vec::new();
        let mut live: HashMap<String, ClipboardHistoryItem> = HashMap::new();
        let mut captured: Vec<CapturedClip> = Vec::new();
        // Deleted-content tombstones (1 Jan 2027): delete must
        // stick even when the item is still the current
        // clipboard / still in Win+V and gets re-read.
        let mut tombstones: Vec<ClipTombstone> = Vec::new();
        let mut winrt_items: Vec<ClipItem> = Vec::new();
        let mut winrt_diag: String;
        let mut history_enabled: bool;
        let mut listener: HWND = HWND::default();
        // Last published signature: identical snapshots are
        // never re-sent (a HistoryChanged burst must not flood
        // the UI channel with multi-MB image clones).
        let mut last_sig: u64 = 0;

        let register = |changed: &Arc<AtomicBool>| -> Vec<i64> {
            let mut out = Vec::new();
            let flag = changed.clone();
            let handler = EventHandler::<ClipboardHistoryChangedEventArgs>::new(move |_, _| {
                flag.store(true, Ordering::Relaxed);
                Ok(())
            });
            if let Ok(t) = Clipboard::HistoryChanged(&handler) {
                out.push(t);
            }
            let flag = changed.clone();
            let handler = EventHandler::<windows::core::IInspectable>::new(move |_, _| {
                flag.store(true, Ordering::Relaxed);
                Ok(())
            });
            if let Ok(t) = Clipboard::HistoryEnabledChanged(&handler) {
                out.push(t);
            }
            out
        };

        // Publish merged state; returns false if UI is gone.
        macro_rules! publish {
            () => {{
                let items = clip_merge_filtered(&captured, &winrt_items, &tombstones);
                let diagnostic = if !winrt_diag.is_empty() {
                    winrt_diag.clone()
                } else if items.is_empty() {
                    "Nothing copied yet — copy anything in Windows and it will show here and in Win+V.".into()
                } else {
                    String::new()
                };
                let sig = {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    history_enabled.hash(&mut h);
                    diagnostic.hash(&mut h);
                    for i in &items {
                        i.id.hash(&mut h);
                        i.hash.hash(&mut h);
                        i.preview.hash(&mut h);
                    }
                    h.finish()
                };
                if sig == last_sig {
                    true
                } else {
                    last_sig = sig;
                    tx.send(ClipState {
                        loaded: true,
                        history_enabled,
                        items,
                        diagnostic,
                    })
                    .is_ok()
                }
            }};
        }

        loop {
            if !enabled {
                match rx.recv() {
                    Ok(ClipCmd::SetEnabled(true)) => {
                        enabled = true;
                        tokens = register(&changed);
                        captured = crate::config::ClipboardHistory::load();
                        tombstones = crate::config::ClipboardDeleted::load();
                        listener = unsafe { create_listener() };
                        // Capture whatever is on the clipboard
                        // right now, so the page is never empty
                        // when something was just copied.
                        if let Some(clip) = unsafe { capture_current(listener) } {
                            // Refresh re-read: deleted content
                            // still on the clipboard stays deleted.
                            if !clip_is_tombstoned_captured(&tombstones, &clip)
                                && clip_capture_insert(&mut captured, clip)
                            {
                                crate::config::ClipboardHistory::save(&captured);
                            }
                        }
                        changed.store(true, Ordering::Relaxed);
                    }
                    Ok(_) => {}
                    Err(_) => return,
                }
                continue;
            }

            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(ClipCmd::SetEnabled(false)) => {
                    enabled = false;
                    for t in tokens.drain(..) {
                        let _ = Clipboard::RemoveHistoryChanged(t);
                        let _ = Clipboard::RemoveHistoryEnabledChanged(t);
                    }
                    if !listener.is_invalid() {
                        unsafe {
                            let _ = RemoveClipboardFormatListener(listener);
                            let _ = DestroyWindow(listener);
                        }
                        listener = HWND::default();
                    }
                    live.clear();
                    continue;
                }
                Ok(ClipCmd::SetEnabled(true)) => {}
                Ok(ClipCmd::Refresh) => {
                    if let Some(clip) = unsafe { capture_current(listener) } {
                        if !clip_is_tombstoned_captured(&tombstones, &clip)
                            && clip_capture_insert(&mut captured, clip)
                        {
                            crate::config::ClipboardHistory::save(&captured);
                        }
                    }
                    changed.store(true, Ordering::Relaxed);
                }
                Ok(ClipCmd::Use(id)) => {
                    if let Some(hex) = id.strip_prefix("brim:") {
                        if let Some(clip) = captured
                            .iter()
                            .find(|c| format!("{:x}", c.hash()) == hex)
                            .cloned()
                        {
                            // Picking it again un-deletes it.
                            if clip_tombstone_clear_for(&mut tombstones, &clip) {
                                crate::config::ClipboardDeleted::save(&tombstones);
                            }
                            unsafe { restore_clip(&clip, listener) };
                            // Listener will re-capture it; dedupe
                            // moves it to front. Do it now too so
                            // the UI updates even if the update
                            // message is coalesced.
                            clip_capture_insert(&mut captured, clip);
                            crate::config::ClipboardHistory::save(&captured);
                        }
                    } else if let Some(item) = live.get(&id) {
                        let before = tombstones.len();
                        tombstones.retain(|t| {
                            !winrt_items
                                .iter()
                                .find(|i| i.id == id)
                                .is_some_and(|i| t.matches_item(i))
                        });
                        if tombstones.len() != before {
                            crate::config::ClipboardDeleted::save(&tombstones);
                        }
                        match Clipboard::SetHistoryItemAsContent(item) {
                            Ok(SetHistoryItemAsContentStatus::Success) => {}
                            Ok(other) => crate::log::warn(&format!(
                                "clipboard SetHistoryItemAsContent status {}",
                                other.0
                            )),
                            Err(e) => crate::log::warn(&format!("clipboard use failed: {e}")),
                        }
                    }
                    changed.store(true, Ordering::Relaxed);
                }
                Ok(ClipCmd::Delete(id)) => {
                    // Delete must sync to Windows (1 Jan 2027
                    // report: item came back because it was
                    // still in Windows clipboard/history).
                    // 1) Tombstone every identity of the item so
                    //    refresh/merge can never re-add it.
                    // 2) Delete matching WinRT history items
                    //    when the API allows it.
                    // 3) If it is the current clipboard content,
                    //    clear the clipboard so it is not
                    //    re-captured and paste no longer yields it.
                    let mut deleted: Vec<CapturedClip> = Vec::new();
                    if let Some(hex) = id.strip_prefix("brim:") {
                        if let Some(clip) = captured
                            .iter()
                            .find(|c| format!("{:x}", c.hash()) == hex)
                            .cloned()
                        {
                            clip_tombstone_add(&mut tombstones, clip.tombstone());
                            deleted.push(clip);
                        }
                        captured.retain(|c| format!("{:x}", c.hash()) != hex);
                    } else if let Some(item) = winrt_items.iter().find(|i| i.id == id).cloned() {
                        clip_tombstone_add(&mut tombstones, clip_item_tombstone(&item));
                        // Also drop any captured twin.
                        let twins: Vec<CapturedClip> = captured
                            .iter()
                            .filter(|c| {
                                tombstones
                                    .iter()
                                    .any(|t| t.matches_captured(c) && t.matches_item(&item))
                            })
                            .cloned()
                            .collect();
                        for twin in &twins {
                            clip_tombstone_add(&mut tombstones, twin.tombstone());
                        }
                        deleted.extend(twins);
                        captured.retain(|c| !clip_is_tombstoned_captured(&tombstones, c));
                    }
                    // WinRT: delete every live item matching a
                    // tombstone for this content (the captured
                    // twin's Win+V entry included).
                    let doomed: Vec<String> = winrt_items
                        .iter()
                        .filter(|i| clip_is_tombstoned_item(&tombstones, i))
                        .map(|i| i.id.clone())
                        .collect();
                    for wid in doomed {
                        if let Some(item) = live.get(&wid) {
                            if let Err(e) = Clipboard::DeleteItemFromHistory(item) {
                                crate::log::warn(&format!(
                                    "clipboard DeleteItemFromHistory failed (tombstone keeps it out of Brim): {e}"
                                ));
                            }
                        }
                    }
                    // Current clipboard still holding deleted
                    // content? Clear it.
                    if let Some(current) = unsafe { capture_current(listener) } {
                        if clip_is_tombstoned_captured(&tombstones, &current)
                            || deleted.iter().any(|d| d.hash() == current.hash())
                        {
                            unsafe { clear_current_clipboard(listener) };
                        }
                    }
                    crate::config::ClipboardHistory::save(&captured);
                    crate::config::ClipboardDeleted::save(&tombstones);
                    changed.store(true, Ordering::Relaxed);
                }
                Ok(ClipCmd::ClearAll) => {
                    // Tombstone everything currently shown so a
                    // refresh/merge cannot resurrect it, clear
                    // Windows history when allowed, and clear
                    // the current clipboard.
                    for clip in &captured {
                        clip_tombstone_add(&mut tombstones, clip.tombstone());
                    }
                    for item in &winrt_items {
                        clip_tombstone_add(&mut tombstones, clip_item_tombstone(item));
                    }
                    captured.clear();
                    crate::config::ClipboardHistory::save(&captured);
                    crate::config::ClipboardDeleted::save(&tombstones);
                    // Same semantics as Win+V "Clear all" when
                    // the API allows it; denied = tombstones
                    // still keep Brim empty.
                    if let Err(e) = Clipboard::ClearHistory() {
                        crate::log::warn(&format!(
                            "clipboard ClearHistory failed (tombstones keep Brim clear): {e}"
                        ));
                    }
                    if let Some(current) = unsafe { capture_current(listener) } {
                        if clip_is_tombstoned_captured(&tombstones, &current) {
                            unsafe { clear_current_clipboard(listener) };
                        }
                    }
                    changed.store(true, Ordering::Relaxed);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            pump_messages();

            // A copy happened somewhere in Windows: capture it.
            if CLIP_UPDATE.swap(false, Ordering::Relaxed) {
                if let Some(clip) = unsafe { capture_current(listener) } {
                    // Genuine new copy event: re-copying deleted
                    // content brings it back (clears tombstone).
                    // Our own restore also lands here, already
                    // un-tombstoned in the Use handler.
                    if clip_tombstone_clear_for(&mut tombstones, &clip) {
                        crate::config::ClipboardDeleted::save(&tombstones);
                    }
                    if clip_capture_insert(&mut captured, clip) {
                        crate::config::ClipboardHistory::save(&captured);
                    }
                }
                changed.store(true, Ordering::Relaxed);
            }

            if changed.swap(false, Ordering::Relaxed) {
                let fetched = fetch_history();
                live = fetched.live;
                winrt_items = fetched.items;
                winrt_diag = fetched.diagnostic;
                history_enabled = fetched.history_enabled;
                if !publish!() {
                    return;
                }
            }
        }
    });
}

#[cfg(windows)]
unsafe fn create_listener() -> windows::Win32::Foundation::HWND {
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Ok(hmodule) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else {
        return HWND::default();
    };
    let hinstance: HINSTANCE = hmodule.into();
    let class_name = w!("TinyNotchClipboardListener");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(listener_wndproc),
        hInstance: hinstance,
        lpszClassName: class_name,
        ..Default::default()
    };
    let _ = RegisterClassW(&wc);
    match CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class_name,
        w!("Brim Clipboard"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        Some(HWND_MESSAGE),
        None,
        Some(hinstance),
        None,
    ) {
        Ok(hwnd) => {
            if let Err(e) = AddClipboardFormatListener(hwnd) {
                crate::log::warn(&format!("clipboard listener failed: {e}"));
            }
            hwnd
        }
        Err(e) => {
            crate::log::warn(&format!("clipboard listener window failed: {e}"));
            HWND::default()
        }
    }
}

/// Empty the current Windows clipboard (delete/clear sync):
/// deleted content must not remain pasteable or be
/// re-captured on the next refresh.
#[cfg(windows)]
unsafe fn clear_current_clipboard(owner: windows::Win32::Foundation::HWND) {
    use windows::Win32::System::DataExchange::*;
    for _ in 0..10 {
        if OpenClipboard(if owner.is_invalid() {
            None
        } else {
            Some(owner)
        })
        .is_ok()
        {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
            return;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    crate::log::warn("clipboard clear: OpenClipboard failed");
}

/// Read every restorable format currently on the clipboard.
/// Retries briefly: the copying app may still hold it open.
#[cfg(windows)]
unsafe fn capture_current(owner: windows::Win32::Foundation::HWND) -> Option<CapturedClip> {
    use windows::core::*;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Ole::*;
    use windows::Win32::UI::Shell::*;

    let mut opened = false;
    for _ in 0..10 {
        if OpenClipboard(if owner.is_invalid() {
            None
        } else {
            Some(owner)
        })
        .is_ok()
        {
            opened = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    if !opened {
        return None;
    }
    let mut clip = CapturedClip::default();

    // Files (Explorer copy).
    if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
        if let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) {
            let hdrop = HDROP(handle.0);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None).min(100);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                if len == 0 || len > 4096 {
                    continue;
                }
                let mut buf = vec![0u16; len as usize + 1];
                let got = DragQueryFileW(hdrop, i, Some(&mut buf));
                if got > 0 {
                    clip.files
                        .push(String::from_utf16_lossy(&buf[..got as usize]));
                }
            }
        }
    }
    // Image: PNG format first (exact bytes), else CF_DIB(V5).
    let png_fmt = RegisterClipboardFormatW(w!("PNG"));
    if png_fmt != 0 {
        if let Some(bytes) = read_global(png_fmt, 8_000_000) {
            if bytes.starts_with(&[137, 80, 78, 71]) {
                clip.image_png = Some(bytes);
            }
        }
    }
    if clip.image_png.is_none() {
        for fmt in [CF_DIBV5.0 as u32, CF_DIB.0 as u32] {
            if let Some(dib) = read_global(fmt, 64_000_000) {
                if let Some(png) = dib_to_png(&dib) {
                    clip.image_png = Some(png);
                    break;
                }
            }
        }
    }
    // Text.
    if let Some(bytes) = read_global(CF_UNICODETEXT.0 as u32, 4_000_000) {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&u| u != 0)
            .take(200_000)
            .collect();
        let text = String::from_utf16_lossy(&units);
        if !text.trim().is_empty() {
            clip.text = Some(text);
        }
    }
    // Rich payloads, restored verbatim.
    let html_fmt = RegisterClipboardFormatW(w!("HTML Format"));
    if html_fmt != 0 {
        clip.html = read_global(html_fmt, 1_000_000);
    }
    let rtf_fmt = RegisterClipboardFormatW(w!("Rich Text Format"));
    if rtf_fmt != 0 {
        clip.rtf = read_global(rtf_fmt, 1_000_000);
    }
    let _ = CloseClipboard();
    if clip.is_empty() {
        None
    } else {
        Some(clip)
    }
}

#[cfg(windows)]
unsafe fn read_global(format: u32, cap: usize) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::*;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    if IsClipboardFormatAvailable(format).is_err() {
        return None;
    }
    let handle = GetClipboardData(format).ok()?;
    let hglobal = HGLOBAL(handle.0);
    let size = GlobalSize(hglobal);
    if size == 0 || size > cap {
        return None;
    }
    let ptr = GlobalLock(hglobal) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
    let _ = GlobalUnlock(hglobal);
    Some(bytes)
}

/// Put a captured entry back on the real Windows clipboard
/// with all its formats; Windows records it in Win+V.
#[cfg(windows)]
unsafe fn restore_clip(clip: &CapturedClip, owner: windows::Win32::Foundation::HWND) {
    use windows::core::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::Ole::*;
    use windows::Win32::UI::Shell::*;

    let mut opened = false;
    for _ in 0..10 {
        if OpenClipboard(if owner.is_invalid() {
            None
        } else {
            Some(owner)
        })
        .is_ok()
        {
            opened = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    if !opened {
        crate::log::warn("clipboard restore: OpenClipboard failed");
        return;
    }
    let _ = EmptyClipboard();
    let set = |format: u32, bytes: &[u8]| {
        if let Ok(hglobal) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) {
            let ptr = GlobalLock(hglobal) as *mut u8;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
                let _ = GlobalUnlock(hglobal);
                // On success the system owns the handle.
                if SetClipboardData(format, Some(HANDLE(hglobal.0))).is_err() {
                    let _ = GlobalFree(Some(hglobal));
                }
            } else {
                let _ = GlobalFree(Some(hglobal));
            }
        }
    };
    if let Some(text) = &clip.text {
        let mut bytes: Vec<u8> = text
            .encode_utf16()
            .chain([0])
            .flat_map(|u| u.to_le_bytes())
            .collect();
        set(CF_UNICODETEXT.0 as u32, &bytes);
        bytes.clear();
    }
    if let Some(html) = &clip.html {
        let fmt = RegisterClipboardFormatW(w!("HTML Format"));
        if fmt != 0 {
            set(fmt, html);
        }
    }
    if let Some(rtf) = &clip.rtf {
        let fmt = RegisterClipboardFormatW(w!("Rich Text Format"));
        if fmt != 0 {
            set(fmt, rtf);
        }
    }
    if let Some(png) = &clip.image_png {
        let fmt = RegisterClipboardFormatW(w!("PNG"));
        if fmt != 0 {
            set(fmt, png);
        }
        if let Some(dib) = png_to_dib(png) {
            set(CF_DIB.0 as u32, &dib);
        }
    }
    if !clip.files.is_empty() {
        // DROPFILES header + double-null-terminated UTF-16 paths.
        let mut bytes = Vec::new();
        let header = DROPFILES {
            pFiles: std::mem::size_of::<DROPFILES>() as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: BOOL(0),
            fWide: BOOL(1),
        };
        bytes.extend_from_slice(std::slice::from_raw_parts(
            &header as *const DROPFILES as *const u8,
            std::mem::size_of::<DROPFILES>(),
        ));
        for f in &clip.files {
            for u in f.encode_utf16().chain([0]) {
                bytes.extend_from_slice(&u.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0, 0]);
        set(CF_HDROP.0 as u32, &bytes);
    }
    let _ = CloseClipboard();
}

/// CF_DIB / CF_DIBV5 bytes -> PNG (24/32bpp BI_RGB, the
/// formats screenshot tools and browsers actually offer).
#[cfg(windows)]
fn dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let u32at =
        |o: usize| -> Option<u32> { Some(u32::from_le_bytes(dib.get(o..o + 4)?.try_into().ok()?)) };
    let i32at =
        |o: usize| -> Option<i32> { Some(i32::from_le_bytes(dib.get(o..o + 4)?.try_into().ok()?)) };
    let header_size = u32at(0)? as usize;
    if header_size < 40 || dib.len() < header_size {
        return None;
    }
    let width = i32at(4)?;
    let height_signed = i32at(8)?;
    let planes = u16::from_le_bytes(dib[12..14].try_into().ok()?);
    let bpp = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32at(16)?;
    if planes != 1 || width <= 0 || width > 8192 || height_signed == 0 || height_signed.abs() > 8192
    {
        return None;
    }
    if bpp != 24 && bpp != 32 {
        return None;
    }
    if compression != 0 && compression != 3 {
        return None; // BI_RGB / BI_BITFIELDS only
    }
    let top_down = height_signed < 0;
    let height = height_signed.unsigned_abs();
    let mut offset = header_size;
    if compression == 3 && header_size == 40 {
        offset += 12; // channel masks follow a plain header
    }
    let stride = (width as usize * bpp as usize).div_ceil(32) * 4;
    if dib.len() < offset + stride * height as usize {
        return None;
    }
    let bytes_pp = (bpp / 8) as usize;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    let mut any_alpha = false;
    for row in 0..height as usize {
        let src_row = if top_down {
            row
        } else {
            height as usize - 1 - row
        };
        for col in 0..width as usize {
            let s = offset + src_row * stride + col * bytes_pp;
            let d = (row * width as usize + col) * 4;
            rgba[d] = dib[s + 2];
            rgba[d + 1] = dib[s + 1];
            rgba[d + 2] = dib[s];
            let a = if bpp == 32 { dib[s + 3] } else { 255 };
            if a != 0 {
                any_alpha = true;
            }
            rgba[d + 3] = a;
        }
    }
    if bpp == 32 && !any_alpha {
        // Many apps leave alpha zeroed; treat as opaque.
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    encode_png(width as u32, height, &rgba)
}

#[cfg(windows)]
fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(rgba, width, height, image::ExtendedColorType::Rgba8)
        .ok()?;
    Some(out)
}

/// PNG bytes -> CF_DIB (32bpp bottom-up BGRA) for restore.
#[cfg(windows)]
fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return None;
    }
    let mut dib = Vec::with_capacity(40 + (width * height * 4) as usize);
    let push32 = |dib: &mut Vec<u8>, v: u32| dib.extend_from_slice(&v.to_le_bytes());
    push32(&mut dib, 40);
    push32(&mut dib, width);
    push32(&mut dib, height);
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    push32(&mut dib, 0); // BI_RGB
    push32(&mut dib, width * height * 4);
    push32(&mut dib, 2835);
    push32(&mut dib, 2835);
    push32(&mut dib, 0);
    push32(&mut dib, 0);
    for row in (0..height).rev() {
        for col in 0..width {
            let px = img.get_pixel(col, row).0;
            dib.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    Some(dib)
}

#[cfg(windows)]
struct Fetched {
    items: Vec<ClipItem>,
    live: std::collections::HashMap<
        String,
        windows::ApplicationModel::DataTransfer::ClipboardHistoryItem,
    >,
    diagnostic: String,
    history_enabled: bool,
}

#[cfg(windows)]
fn fetch_history() -> Fetched {
    use std::collections::HashMap;
    use windows::ApplicationModel::DataTransfer::*;

    let denied = |history_enabled: bool, diagnostic: String| Fetched {
        items: Vec::new(),
        live: HashMap::new(),
        diagnostic,
        history_enabled,
    };
    let history_enabled = Clipboard::IsHistoryEnabled().unwrap_or(false);
    let result = match Clipboard::GetHistoryItemsAsync()
        .map_err(|e| format!("{e}"))
        .and_then(|op| wait_async(&op, Duration::from_secs(3)))
    {
        Ok(r) => r,
        Err(e) => {
            crate::log::warn(&format!("clipboard GetHistoryItemsAsync failed: {e}"));
            return denied(true, capture_only_note());
        }
    };
    match result.Status() {
        Ok(ClipboardHistoryItemsResultStatus::Success) => {}
        Ok(ClipboardHistoryItemsResultStatus::ClipboardHistoryDisabled) => {
            return denied(
                false,
                "Win+V history is off in Windows, but Brim still records copies itself. Turn Win+V on in Settings → System → Clipboard to sync both.".into(),
            );
        }
        Ok(ClipboardHistoryItemsResultStatus::AccessDenied) => {
            // The user's exact case: Win+V works, Windows
            // still denies the history API to Brim.
            return denied(history_enabled, capture_only_note());
        }
        _ => return denied(history_enabled, capture_only_note()),
    }

    let mut live = HashMap::new();
    let mut items = Vec::new();
    if let Ok(view) = result.Items() {
        let count = view.Size().unwrap_or(0).min(MAX_ITEMS as u32);
        for i in 0..count {
            let Ok(item) = view.GetAt(i) else { continue };
            let id = item
                .Id()
                .map(|h| h.to_string())
                .unwrap_or_else(|_| format!("item-{i}"));
            let (kind, preview, hash, image_png) = describe(&item);
            items.push(ClipItem {
                id: id.clone(),
                kind,
                preview,
                hash,
                image_png,
            });
            live.insert(id, item);
        }
    }
    Fetched {
        items,
        live,
        diagnostic: String::new(),
        history_enabled,
    }
}

fn capture_only_note() -> String {
    "Windows won't let Brim read Win+V directly, so Brim records every copy itself — text, images and files show here, and Win+V records them too. Items copied before this version can't be imported.".into()
}

/// Preview + full-content hash for one WinRT history item.
#[cfg(windows)]
fn describe(
    item: &windows::ApplicationModel::DataTransfer::ClipboardHistoryItem,
) -> (ClipKind, String, u64, Option<Vec<u8>>) {
    use windows::ApplicationModel::DataTransfer::*;
    let Ok(content) = item.Content() else {
        return (ClipKind::Other, "Clipboard item".into(), 0, None);
    };
    let has = |fmt: windows::core::Result<windows::core::HSTRING>| -> bool {
        fmt.and_then(|f| content.Contains(&f)).unwrap_or(false)
    };
    if has(StandardDataFormats::StorageItems()) {
        if let Ok(op) = content.GetStorageItemsAsync() {
            if let Ok(files) = wait_async(&op, Duration::from_secs(2)) {
                let mut names = Vec::new();
                let mut paths = Vec::new();
                for i in 0..files.Size().unwrap_or(0).min(100) {
                    if let Ok(f) = files.GetAt(i) {
                        if let Ok(name) = f.Name() {
                            names.push(name.to_string());
                        }
                        if let Ok(path) = f.Path() {
                            paths.push(path.to_string());
                        }
                    }
                }
                if !names.is_empty() {
                    let hash = crate::state::art_hash(paths.join("\n").as_bytes());
                    return (ClipKind::Files, names.join("\n"), hash, None);
                }
            }
        }
        return (ClipKind::Files, "Files".into(), 0, None);
    }
    if has(StandardDataFormats::Bitmap()) {
        let png = content
            .GetBitmapAsync()
            .ok()
            .and_then(|op| wait_async(&op, Duration::from_secs(2)).ok())
            .and_then(|reference| {
                windows::core::Interface::cast::<
                    windows::Storage::Streams::IRandomAccessStreamReference,
                >(&reference)
                .ok()
            })
            .and_then(|reference| read_thumbnail(&reference));
        let hash = png.as_deref().map(crate::state::art_hash).unwrap_or(0);
        return (ClipKind::Image, "Image".into(), hash, png);
    }
    if has(StandardDataFormats::Text()) {
        if let Ok(op) = content.GetTextAsync() {
            if let Ok(text) = wait_async(&op, Duration::from_secs(2)) {
                let text = text.to_string();
                if !text.trim().is_empty() {
                    let hash = crate::state::art_hash(text.as_bytes());
                    let preview: String = text.chars().take(MAX_PREVIEW_CHARS).collect();
                    return (ClipKind::Text, preview, hash, None);
                }
            }
        }
    }
    if has(StandardDataFormats::WebLink()) || has(StandardDataFormats::ApplicationLink()) {
        return (ClipKind::Other, "Link".into(), 0, None);
    }
    (ClipKind::Other, "Clipboard item".into(), 0, None)
}
