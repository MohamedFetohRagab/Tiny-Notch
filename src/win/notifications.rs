//! Windows notification listener thread, click-to-open, dismiss sync.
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
        let mut diagnostic: String;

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
                        if changed.load(Ordering::Relaxed) || std::time::Instant::now() >= deadline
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
    let list =
        wait_async(&op, Duration::from_secs(4)).map_err(|m| format!("GetNotifications: {m}"))?;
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
                    if logo_cache.len() >= 32 {
                        logo_cache.clear();
                    }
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
