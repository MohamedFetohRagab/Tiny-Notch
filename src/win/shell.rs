//! Shell helpers: clock, start-with-Windows, launch, installed apps, pickers, app icons, OLE file drag.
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

/// Local UTC offset in seconds (for note reminder parsing):
/// local wall time as-if-UTC minus actual unix time.
pub fn local_utc_offset_secs() -> i64 {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    let local_as_utc = crate::state::civil_to_days(t.wYear as i64, t.wMonth as u32, t.wDay as u32)
        * 86400
        + t.wHour as i64 * 3600
        + t.wMinute as i64 * 60
        + t.wSecond as i64;
    // Round to nearest minute (offsets are minute-aligned).
    ((local_as_utc - crate::state::now_unix()) as f64 / 60.0).round() as i64 * 60
}

/// Local timestamp for camera file names: YYYYMMDD-HHMMSS.
pub fn local_stamp() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Folder picker for the camera save folder (Settings).
pub fn pick_folder() -> Option<String> {
    use windows::Win32::UI::Shell::*;
    unsafe {
        let title: Vec<u16> = "Choose camera folder\0".encode_utf16().collect();
        let info = BROWSEINFOW {
            lpszTitle: PCWSTR(title.as_ptr()),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..Default::default()
        };
        let pidl = SHBrowseForFolderW(&info);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, &mut buf).as_bool();
        windows::Win32::System::Com::CoTaskMemFree(Some(pidl as *const core::ffi::c_void));
        if !ok {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path = String::from_utf16_lossy(&buf[..end]);
        if path.is_empty() {
            None
        } else {
            Some(path)
        }
    }
}

/// Open a folder in Explorer (camera page button).
pub fn open_folder(path: &str) {
    let _ = std::fs::create_dir_all(path);
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}

pub fn start_with_windows_enabled() -> bool {
    use windows::Win32::System::Registry::*;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            w!("TinyNotch"),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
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
                let v: Vec<u16> = format!("\"{}\"", exe.display())
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
                let rc = RegSetValueExW(key, name, None, REG_SZ, Some(bytes));
                if rc.is_err() {
                    crate::log::warn(&format!("start-with-windows registry write failed: {rc:?}"));
                }
            }
        } else {
            let _ = RegDeleteValueW(key, name);
        }
        let _ = RegCloseKey(key);
    }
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
    out.sort_by_key(|a| a.0.to_lowercase());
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
    let has_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    let mut rgba = Vec::with_capacity(bgra.len());
    for (i, px) in bgra.as_chunks::<4>().0.iter().enumerate() {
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
            if fmt.cfFormat != CF_HDROP.0 || (fmt.tymed & TYMED_HGLOBAL.0 as u32) == 0 {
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
            if (*pformatetc).cfFormat == CF_HDROP.0 {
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
