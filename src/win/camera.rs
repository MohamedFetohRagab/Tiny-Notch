//! Camera worker (1 Jan 2027): WinRT MediaCapture +
//! MediaFrameReader on its own MTA thread. The UI thread
//! never blocks on camera init/permission (hang lesson):
//! commands go in, preview frames + status come out.
//! Camera is only initialized while the Camera page is
//! open (privacy + performance); Stop releases it.
//! Photo = JPG, recording = MP4 (H.264/AAC when mic
//! allowed, video-only fallback), saved to the configured
//! folder. Permission denial / no camera = clear status
//! text in the page, never a crash or hang.
#![allow(unused_imports)]
#[cfg(windows)]
use super::common::*;
use crate::state::*;
use std::sync::mpsc::{Receiver, Sender};
#[cfg(windows)]
use std::time::Duration;

#[cfg(not(windows))]
pub fn spawn_camera(_tx: Sender<CameraState>, _rx: Receiver<CameraCmd>) {}

#[cfg(windows)]
pub fn spawn_camera(tx: Sender<CameraState>, rx: Receiver<CameraCmd>) {
    std::thread::spawn(move || {
        ro_init_mta();
        use windows::Devices::Enumeration::*;
        use windows::Graphics::Imaging::*;
        use windows::Media::Capture::Frames::*;
        use windows::Media::Capture::*;
        use windows::Media::MediaProperties::*;
        use windows::Storage::*;

        let mut capture: Option<MediaCapture> = None;
        let mut reader: Option<MediaFrameReader> = None;
        let mut folder = String::new();
        let mut recording = false;
        let mut status = String::new();
        let mut last_saved = String::new();
        let mut last_frame_at = std::time::Instant::now() - Duration::from_secs(1);

        let publish = |tx: &Sender<CameraState>,
                       status: &str,
                       frame: Option<(u32, u32, Vec<u8>)>,
                       recording: bool,
                       last_saved: &str|
         -> bool {
            tx.send(CameraState {
                status: status.to_string(),
                frame,
                recording,
                last_saved: last_saved.to_string(),
            })
            .is_ok()
        };

        loop {
            let timeout = if reader.is_some() {
                Duration::from_millis(66)
            } else {
                Duration::from_millis(500)
            };
            match rx.recv_timeout(timeout) {
                Ok(CameraCmd::Start { folder: f }) => {
                    folder = f;
                    if capture.is_some() {
                        continue;
                    }
                    status = "Starting camera…".into();
                    if !publish(&tx, &status, None, recording, &last_saved) {
                        return;
                    }
                    match start_capture() {
                        Ok((cap, read)) => {
                            capture = Some(cap);
                            reader = Some(read);
                            status = "Camera on".into();
                        }
                        Err(msg) => {
                            status = msg;
                            capture = None;
                            reader = None;
                        }
                    }
                    if !publish(&tx, &status, None, recording, &last_saved) {
                        return;
                    }
                }
                Ok(CameraCmd::Stop) => {
                    if recording {
                        if let Some(cap) = &capture {
                            if let Ok(op) = cap.StopRecordAsync() {
                                let _ = wait_action(&op, Duration::from_secs(5));
                            }
                        }
                        recording = false;
                    }
                    if let Some(read) = reader.take() {
                        if let Ok(op) = read.StopAsync() {
                            let _ = wait_action(&op, Duration::from_secs(3));
                        }
                    }
                    capture = None;
                    status = String::new();
                    if !publish(&tx, &status, None, recording, &last_saved) {
                        return;
                    }
                }
                Ok(CameraCmd::Photo) => {
                    if let Some(cap) = &capture {
                        match save_photo(cap, &folder) {
                            Ok(name) => {
                                last_saved = format!("Saved {name}");
                                status = "Camera on".into();
                            }
                            Err(e) => status = format!("Photo failed: {e}"),
                        }
                        if !publish(&tx, &status, None, recording, &last_saved) {
                            return;
                        }
                    }
                }
                Ok(CameraCmd::ToggleRecord) => {
                    if let Some(cap) = &capture {
                        if recording {
                            match cap
                                .StopRecordAsync()
                                .map_err(|e| format!("{e}"))
                                .and_then(|op| wait_action(&op, Duration::from_secs(8)))
                            {
                                Ok(()) => {
                                    recording = false;
                                    status = "Camera on".into();
                                }
                                Err(e) => status = format!("Stop recording failed: {e}"),
                            }
                        } else {
                            match start_recording(cap, &folder) {
                                Ok(name) => {
                                    recording = true;
                                    last_saved = format!("Recording {name}");
                                    status = "Recording…".into();
                                }
                                Err(e) => status = format!("Recording failed: {e}"),
                            }
                        }
                        if !publish(&tx, &status, None, recording, &last_saved) {
                            return;
                        }
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            pump_messages();
            // Preview frames, throttled to ~15fps, downscaled
            // in the page texture step. Latest frame only.
            if let Some(read) = &reader {
                if last_frame_at.elapsed() >= Duration::from_millis(66) {
                    if let Some(frame) = grab_frame(read) {
                        last_frame_at = std::time::Instant::now();
                        if !publish(&tx, &status, Some(frame), recording, &last_saved) {
                            return;
                        }
                    }
                }
            }
        }
    });
}

#[cfg(windows)]
fn start_capture() -> Result<
    (
        windows::Media::Capture::MediaCapture,
        windows::Media::Capture::Frames::MediaFrameReader,
    ),
    String,
> {
    use windows::Devices::Enumeration::*;
    use windows::Media::Capture::Frames::*;
    use windows::Media::Capture::*;

    // Any camera at all? Clear message instead of a hang.
    let devices = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)
        .map_err(|e| format!("Camera check failed: {e}"))
        .and_then(|op| wait_async(&op, Duration::from_secs(5)))?;
    if devices.Size().unwrap_or(0) == 0 {
        return Err("No camera found on this PC.".into());
    }
    let device_id = devices
        .GetAt(0)
        .and_then(|d| d.Id())
        .map_err(|e| format!("Camera check failed: {e}"))?;

    // AudioAndVideo first (recordings get sound); if the mic
    // permission blocks it, fall back to video-only. Camera
    // privacy denial surfaces here as an init error.
    let mut last_err = String::new();
    for mode in [
        StreamingCaptureMode::AudioAndVideo,
        StreamingCaptureMode::Video,
    ] {
        let capture = MediaCapture::new().map_err(|e| format!("Camera failed: {e}"))?;
        let settings =
            MediaCaptureInitializationSettings::new().map_err(|e| format!("Camera failed: {e}"))?;
        let _ = settings.SetVideoDeviceId(&device_id);
        let _ = settings.SetStreamingCaptureMode(mode);
        let init = capture
            .InitializeWithSettingsAsync(&settings)
            .map_err(|e| format!("{e}"))
            .and_then(|op| wait_action(&op, Duration::from_secs(10)));
        match init {
            Ok(()) => {
                // Color frame source for preview.
                let sources = capture
                    .FrameSources()
                    .map_err(|e| format!("Camera failed: {e}"))?;
                let mut chosen = None;
                let mut fallback = None;
                for pair in sources.into_iter() {
                    let source = pair.Value().map_err(|e| format!("Camera failed: {e}"))?;
                    if fallback.is_none() {
                        fallback = Some(source.clone());
                    }
                    if let Ok(info) = source.Info() {
                        if info.SourceKind().unwrap_or(MediaFrameSourceKind::Custom)
                            == MediaFrameSourceKind::Color
                        {
                            chosen = Some(source);
                            break;
                        }
                    }
                }
                let source = chosen
                    .or(fallback)
                    .ok_or_else(|| "Camera has no preview source.".to_string())?;
                let reader = capture
                    .CreateFrameReaderAsync(&source)
                    .map_err(|e| format!("Camera preview failed: {e}"))
                    .and_then(|op| wait_async(&op, Duration::from_secs(5)))?;
                let _ = reader.SetAcquisitionMode(MediaFrameReaderAcquisitionMode::Realtime);
                reader
                    .StartAsync()
                    .map_err(|e| format!("Camera preview failed: {e}"))
                    .and_then(|op| wait_async(&op, Duration::from_secs(5)))?;
                return Ok((capture, reader));
            }
            Err(e) => last_err = e,
        }
    }
    Err(format!(
        "Camera blocked or busy. Allow camera access in Windows Settings → Privacy → Camera, then reopen this page. ({last_err})"
    ))
}

#[cfg(windows)]
fn grab_frame(
    reader: &windows::Media::Capture::Frames::MediaFrameReader,
) -> Option<(u32, u32, Vec<u8>)> {
    use windows::Graphics::Imaging::*;
    let frame = reader.TryAcquireLatestFrame().ok()?;
    let video = frame.VideoMediaFrame().ok()?;
    let bitmap = video.SoftwareBitmap().ok()?;
    let converted = SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Rgba8).unwrap_or(bitmap);
    let w = converted.PixelWidth().ok()? as u32;
    let h = converted.PixelHeight().ok()? as u32;
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let buffer = converted.LockBuffer(BitmapBufferAccessMode::Read).ok()?;
    let stride = buffer
        .GetPlaneDescription(0)
        .map(|p| p.Stride)
        .unwrap_or((w * 4) as i32);
    let reference = buffer.CreateReference().ok()?;
    let access: windows::Win32::System::WinRT::IMemoryBufferByteAccess =
        windows::core::Interface::cast(&reference).ok()?;
    let mut ptr: *mut u8 = std::ptr::null_mut();
    let mut len: u32 = 0;
    unsafe {
        access.GetBuffer(&mut ptr, &mut len).ok()?;
    }
    if ptr.is_null() || len == 0 {
        return None;
    }
    let raw = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    // Copy rows honoring stride, downscale to <=640 wide.
    let scale = if w > 640 { 640.0 / w as f32 } else { 1.0 };
    let out_w = ((w as f32 * scale) as u32).max(1);
    let out_h = ((h as f32 * scale) as u32).max(1);
    let mut rgba = vec![0u8; (out_w * out_h * 4) as usize];
    for y in 0..out_h {
        let src_y = ((y as f32 / scale) as u32).min(h - 1);
        let row = (src_y as i32 * stride) as usize;
        for x in 0..out_w {
            let src_x = ((x as f32 / scale) as u32).min(w - 1);
            let s = row + (src_x * 4) as usize;
            let d = ((y * out_w + x) * 4) as usize;
            if s + 4 <= raw.len() {
                rgba[d..d + 4].copy_from_slice(&raw[s..s + 4]);
                rgba[d + 3] = 255;
            }
        }
    }
    Some((out_w, out_h, rgba))
}

#[cfg(windows)]
fn storage_file(folder: &str, name: &str) -> Result<windows::Storage::StorageFile, String> {
    use windows::Storage::*;
    std::fs::create_dir_all(folder).map_err(|e| format!("folder: {e}"))?;
    let storage_folder = windows::Storage::StorageFolder::GetFolderFromPathAsync(
        &windows::core::HSTRING::from(folder),
    )
    .map_err(|e| format!("folder: {e}"))
    .and_then(|op| wait_async(&op, Duration::from_secs(5)))?;
    storage_folder
        .CreateFileAsync(
            &windows::core::HSTRING::from(name),
            CreationCollisionOption::GenerateUniqueName,
        )
        .map_err(|e| format!("file: {e}"))
        .and_then(|op| wait_async(&op, Duration::from_secs(5)))
}

#[cfg(windows)]
fn stamp_name(prefix: &str, ext: &str) -> String {
    format!("{prefix}-{}.{ext}", super::local_stamp())
}

#[cfg(windows)]
fn save_photo(
    capture: &windows::Media::Capture::MediaCapture,
    folder: &str,
) -> Result<String, String> {
    use windows::Media::MediaProperties::*;
    let name = stamp_name("Brim", "jpg");
    let file = storage_file(folder, &name)?;
    let props = ImageEncodingProperties::CreateJpeg().map_err(|e| format!("{e}"))?;
    capture
        .CapturePhotoToStorageFileAsync(&props, &file)
        .map_err(|e| format!("{e}"))
        .and_then(|op| wait_action(&op, Duration::from_secs(10)))?;
    Ok(file.Name().map(|n| n.to_string()).unwrap_or(name))
}

#[cfg(windows)]
fn start_recording(
    capture: &windows::Media::Capture::MediaCapture,
    folder: &str,
) -> Result<String, String> {
    use windows::Media::MediaProperties::*;
    let name = stamp_name("Brim", "mp4");
    let file = storage_file(folder, &name)?;
    // MP4 H.264/AAC, auto quality (camera's own resolution).
    let profile =
        MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto).map_err(|e| format!("{e}"))?;
    capture
        .StartRecordToStorageFileAsync(&profile, &file)
        .map_err(|e| format!("{e}"))
        .and_then(|op| wait_action(&op, Duration::from_secs(10)))?;
    Ok(file.Name().map(|n| n.to_string()).unwrap_or(name))
}
