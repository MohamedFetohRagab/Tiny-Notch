//! Clipboard history thread (31 Dec 2026): synchronous with
//! Windows by construction — items come from the real WinRT
//! history (`Clipboard::GetHistoryItemsAsync`, the same store
//! Win+V shows), `HistoryChanged` fires on every copy anywhere
//! in Windows, and picking/deleting/clearing in Brim calls
//! `SetHistoryItemAsContent` / `DeleteItemFromHistory` /
//! `ClearHistory`, so Windows sees the same change. Brim keeps
//! no shadow list. The only Brim-local part is the pin
//! (config::ClipboardPins): the history API does not expose
//! Windows' own pin state, and the user asked for Brim's pin
//! to be independent anyway.
//!
//! Disabled page = no background work: until the app sends
//! SetEnabled(true) (and again after SetEnabled(false)) this
//! thread registers no event handler and only waits for
//! commands. Known API limits, surfaced truthfully on the
//! page: history must be turned on in Windows Settings
//! (ClipboardHistoryDisabled), and some Windows builds deny
//! history access to unpackaged apps (AccessDenied) — the
//! diagnostic line says which one happened instead of
//! showing a silent empty list.
#![allow(unused_imports)]
#[cfg(windows)]
use super::common::*;
use crate::state::*;
use std::sync::mpsc::{Receiver, Sender};
#[cfg(windows)]
use std::time::Duration;

const MAX_ITEMS: usize = 25; // Windows' own history cap
const MAX_PREVIEW_CHARS: usize = 600;

pub fn spawn_clipboard(tx: Sender<ClipState>, rx: Receiver<ClipCmd>) {
    std::thread::spawn(move || {
        ro_init_mta();
        use std::collections::HashMap;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        use windows::ApplicationModel::DataTransfer::*;
        use windows::Foundation::EventHandler;

        let changed = Arc::new(AtomicBool::new(false));
        let mut enabled = false;
        let mut tokens: Vec<i64> = Vec::new();
        // Live history item objects by id, for use/delete.
        // Replaced wholesale on every fetch.
        let mut live: HashMap<String, ClipboardHistoryItem> = HashMap::new();

        let register = |changed: &Arc<AtomicBool>| -> Vec<i64> {
            let mut out = Vec::new();
            let flag = changed.clone();
            let handler = EventHandler::<ClipboardHistoryChangedEventArgs>::new(move |_, _| {
                flag.store(true, Ordering::Relaxed);
                Ok(())
            });
            match Clipboard::HistoryChanged(&handler) {
                Ok(t) => out.push(t),
                Err(e) => crate::log::warn(&format!("clipboard HistoryChanged failed: {e}")),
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

        loop {
            // Idle until enabled: zero background work while
            // the page is disabled in Settings.
            if !enabled {
                match rx.recv() {
                    Ok(ClipCmd::SetEnabled(true)) => {
                        enabled = true;
                        tokens = register(&changed);
                        changed.store(true, Ordering::Relaxed);
                    }
                    Ok(_) => {}
                    Err(_) => return,
                }
                continue;
            }

            // Drain commands (short timeout so HistoryChanged
            // is noticed promptly without busy-looping).
            match rx.recv_timeout(Duration::from_millis(200)) {
                Ok(ClipCmd::SetEnabled(false)) => {
                    enabled = false;
                    for t in tokens.drain(..) {
                        let _ = Clipboard::RemoveHistoryChanged(t);
                        let _ = Clipboard::RemoveHistoryEnabledChanged(t);
                    }
                    live.clear();
                    continue;
                }
                Ok(ClipCmd::SetEnabled(true)) => {}
                Ok(ClipCmd::Refresh) => changed.store(true, Ordering::Relaxed),
                Ok(ClipCmd::Use(id)) => {
                    if let Some(item) = live.get(&id) {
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
                    if let Some(item) = live.get(&id) {
                        if let Err(e) = Clipboard::DeleteItemFromHistory(item) {
                            crate::log::warn(&format!("clipboard delete failed: {e}"));
                        }
                    }
                    changed.store(true, Ordering::Relaxed);
                }
                Ok(ClipCmd::ClearAll) => {
                    // Note: ClearHistory also removes items the
                    // user pinned in Win+V itself — that is
                    // Windows' semantics for this call, same as
                    // "Clear all" in the Win+V panel.
                    if let Err(e) = Clipboard::ClearHistory() {
                        crate::log::warn(&format!("clipboard clear failed: {e}"));
                    }
                    changed.store(true, Ordering::Relaxed);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            pump_messages();

            if changed.swap(false, Ordering::Relaxed) {
                let (state, new_live) = fetch_history();
                live = new_live;
                if tx.send(state).is_err() {
                    return;
                }
            }
        }
    });
}

#[cfg(windows)]
fn fetch_history() -> (
    ClipState,
    std::collections::HashMap<
        String,
        windows::ApplicationModel::DataTransfer::ClipboardHistoryItem,
    >,
) {
    use std::collections::HashMap;
    use windows::ApplicationModel::DataTransfer::*;

    let mut live = HashMap::new();
    let history_enabled = Clipboard::IsHistoryEnabled().unwrap_or(false);
    let result = match Clipboard::GetHistoryItemsAsync()
        .map_err(|e| format!("{e}"))
        .and_then(|op| wait_async(&op, Duration::from_secs(3)))
    {
        Ok(r) => r,
        Err(e) => {
            return (
                ClipState {
                    loaded: true,
                    history_enabled,
                    items: Vec::new(),
                    diagnostic: format!("Clipboard history unavailable: {e}"),
                },
                live,
            )
        }
    };
    match result.Status() {
        Ok(ClipboardHistoryItemsResultStatus::Success) => {}
        Ok(ClipboardHistoryItemsResultStatus::ClipboardHistoryDisabled) => {
            return (
                ClipState {
                    loaded: true,
                    history_enabled: false,
                    items: Vec::new(),
                    diagnostic:
                        "Clipboard history is off in Windows. Turn it on in Settings → System → Clipboard (same switch as Win+V), then copies will appear here."
                            .into(),
                },
                live,
            )
        }
        Ok(ClipboardHistoryItemsResultStatus::AccessDenied) => {
            return (
                ClipState {
                    loaded: true,
                    history_enabled,
                    items: Vec::new(),
                    diagnostic:
                        "Windows denied clipboard-history access to Brim, so Win+V items can't be mirrored here."
                            .into(),
                },
                live,
            )
        }
        _ => {
            return (
                ClipState {
                    loaded: true,
                    history_enabled,
                    items: Vec::new(),
                    diagnostic: "Clipboard history returned an unknown status.".into(),
                },
                live,
            )
        }
    }

    let mut items = Vec::new();
    if let Ok(view) = result.Items() {
        let count = view.Size().unwrap_or(0).min(MAX_ITEMS as u32);
        for i in 0..count {
            let Ok(item) = view.GetAt(i) else { continue };
            let id = item
                .Id()
                .map(|h| h.to_string())
                .unwrap_or_else(|_| format!("item-{i}"));
            let (kind, preview, image_png) = describe(&item);
            let hash = if preview.is_empty() {
                0
            } else {
                crate::state::art_hash(preview.as_bytes())
            };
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
    let diagnostic = if items.is_empty() {
        "Nothing copied yet — copy anything in Windows and it will show here and in Win+V.".into()
    } else {
        String::new()
    };
    (
        ClipState {
            loaded: true,
            history_enabled,
            items,
            diagnostic,
        },
        live,
    )
}

/// Preview for one history item. Text first (most copies),
/// then files (names), then image (thumbnail bytes, capped
/// by read_thumbnail), else a plain label. Every async read
/// is time-boxed; a slow item degrades to its label instead
/// of hanging the list.
#[cfg(windows)]
fn describe(
    item: &windows::ApplicationModel::DataTransfer::ClipboardHistoryItem,
) -> (ClipKind, String, Option<Vec<u8>>) {
    use windows::ApplicationModel::DataTransfer::*;
    let Ok(content) = item.Content() else {
        return (ClipKind::Other, "Clipboard item".into(), None);
    };
    let has = |fmt: windows::core::Result<windows::core::HSTRING>| -> bool {
        fmt.and_then(|f| content.Contains(&f)).unwrap_or(false)
    };
    if has(StandardDataFormats::Text()) {
        if let Ok(op) = content.GetTextAsync() {
            if let Ok(text) = wait_async(&op, Duration::from_secs(2)) {
                let text = text.to_string();
                let preview: String = text.chars().take(MAX_PREVIEW_CHARS).collect();
                if !preview.trim().is_empty() {
                    return (ClipKind::Text, preview, None);
                }
            }
        }
    }
    if has(StandardDataFormats::StorageItems()) {
        if let Ok(op) = content.GetStorageItemsAsync() {
            if let Ok(files) = wait_async(&op, Duration::from_secs(2)) {
                let mut names = Vec::new();
                for i in 0..files.Size().unwrap_or(0).min(8) {
                    if let Ok(f) = files.GetAt(i) {
                        if let Ok(name) = f.Name() {
                            names.push(name.to_string());
                        }
                    }
                }
                if !names.is_empty() {
                    return (ClipKind::Files, names.join("\n"), None);
                }
            }
        }
        return (ClipKind::Files, "Files".into(), None);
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
        return (ClipKind::Image, "Image".into(), png);
    }
    if has(StandardDataFormats::WebLink()) || has(StandardDataFormats::ApplicationLink()) {
        return (ClipKind::Other, "Link".into(), None);
    }
    (ClipKind::Other, "Clipboard item".into(), None)
}
