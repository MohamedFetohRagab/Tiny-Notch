//! Connected Bluetooth devices + battery (SetupAPI, WinRT, GATT).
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
    out.sort_by_key(|a| a.name.to_lowercase());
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
        let Ok(list) = DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|o| o.get())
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
        .as_chunks::<2>()
        .0
        .iter()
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
                if let Ok(value) = map.Lookup(&HSTRING::from("System.Devices.Aep.IsConnected")) {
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
                if let Ok(value) = map.Lookup(&HSTRING::from("System.Devices.Aep.ContainerId")) {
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
