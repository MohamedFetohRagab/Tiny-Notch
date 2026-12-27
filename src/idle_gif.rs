//! v19 idle/sleep GIF: the user uploads a .gif in Settings and
//! it plays in the collapsed pill when idle (replacing the
//! default mascot). Frames are decoded once, downscaled to fit
//! the pill, and capped so a huge GIF cannot blow up RAM:
//! file <= 10 MB, <= 120 frames, each frame <= 96x96 px
//! (120 * 96 * 96 * 4 B ~= 4.4 MB worst case, usually far less).

use eframe::egui;
use std::time::Duration;

pub const MAX_GIF_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_FRAMES: usize = 120;
pub const MAX_FRAME_PX: u32 = 96;

pub struct IdleGif {
    pub frames: Vec<(egui::TextureHandle, Duration)>,
    pub total: Duration,
}

impl IdleGif {
    /// Frame to show `elapsed` after the idle state started.
    pub fn frame_at(&self, elapsed: Duration) -> Option<&egui::TextureHandle> {
        frame_index_at(self.frames.iter().map(|(_, d)| *d), self.total, elapsed)
            .map(|i| &self.frames[i].0)
    }
}

/// Index of the frame showing `elapsed` into a looping
/// animation with these per-frame delays. Pure, so playback
/// timing is unit-testable without textures.
fn frame_index_at(
    mut delays: impl Iterator<Item = Duration>,
    total: Duration,
    elapsed: Duration,
) -> Option<usize> {
    if total.is_zero() {
        // No frames, or all-zero delays: first frame if any.
        return delays.next().map(|_| 0);
    }
    let mut t = Duration::from_nanos((elapsed.as_nanos() % total.as_nanos()) as u64);
    let mut last = 0;
    for (i, delay) in delays.enumerate() {
        last = i;
        if t < delay {
            return Some(i);
        }
        t -= delay;
    }
    Some(last)
}

/// GIF frame delay in ms from the decoder's rational value.
/// Browsers clamp tiny delays to ~100 ms; do the same so a
/// 0-delay GIF does not spin.
fn clamp_delay_ms(num: u32, den: u32) -> u64 {
    let ms = num.checked_div(den).unwrap_or(100);
    if ms < 20 {
        100
    } else {
        ms as u64
    }
}

/// GIF87a / GIF89a signature check.
fn is_gif_header(bytes: &[u8]) -> bool {
    bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a")
}

/// True only for a plain file name (no separators, no `..`).
/// The stored idle-GIF name comes back from config, so the
/// delete path must never let it escape the config folder.
fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '\0'])
        && std::path::Path::new(name)
            .file_name()
            .is_some_and(|f| f.to_str() == Some(name))
}

/// Decode GIF bytes into capped, downscaled textures.
/// Returns Err with a user-readable reason on bad/oversize input.
pub fn load_idle_gif(ctx: &egui::Context, bytes: &[u8]) -> Result<IdleGif, String> {
    use image::AnimationDecoder;
    if bytes.len() as u64 > MAX_GIF_BYTES {
        return Err("GIF is larger than 10 MB".into());
    }
    let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes))
        .map_err(|_| "That file is not a valid GIF".to_string())?;
    let frames = decoder
        .into_frames()
        .take(MAX_FRAMES)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Could not decode that GIF".to_string())?;
    if frames.is_empty() {
        return Err("That GIF has no frames".into());
    }
    let mut out = Vec::with_capacity(frames.len());
    let mut total = Duration::ZERO;
    for (i, frame) in frames.into_iter().enumerate() {
        let (num, den) = frame.delay().numer_denom_ms();
        let delay = Duration::from_millis(clamp_delay_ms(num, den));
        total += delay;
        let img = frame.into_buffer();
        let img = if img.width() > MAX_FRAME_PX || img.height() > MAX_FRAME_PX {
            image::imageops::resize(
                &img,
                MAX_FRAME_PX,
                MAX_FRAME_PX,
                image::imageops::FilterType::Triangle,
            )
        } else {
            img
        };
        let size = [img.width() as usize, img.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let tex = ctx.load_texture(format!("idle-gif-{i}"), color, egui::TextureOptions::LINEAR);
        out.push((tex, delay));
    }
    Ok(IdleGif { frames: out, total })
}

/// Validate + copy an uploaded GIF into the config folder.
/// Returns the stored file name for config.
pub fn store_idle_gif(src: &std::path::Path) -> Result<String, String> {
    let meta = std::fs::metadata(src).map_err(|e| e.to_string())?;
    if meta.len() > MAX_GIF_BYTES {
        return Err("GIF is larger than 10 MB".into());
    }
    let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
    if !is_gif_header(&bytes) {
        return Err("That file is not a GIF".into());
    }
    let dir = crate::config::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = "idle.gif".to_string();
    std::fs::write(dir.join(&name), &bytes).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn remove_idle_gif(name: &str) {
    if is_plain_file_name(name) {
        if let Err(e) = std::fs::remove_file(crate::config::config_dir().join(name)) {
            crate::log::warn(&format!("idle gif delete failed: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn delays(ms: &[u64]) -> Vec<Duration> {
        ms.iter().map(|m| Duration::from_millis(*m)).collect()
    }

    fn index_at(d: &[Duration], elapsed: Duration) -> Option<usize> {
        frame_index_at(d.iter().copied(), d.iter().sum(), elapsed)
    }

    #[test]
    fn caps_are_sane() {
        assert_eq!(MAX_FRAMES, 120);
        assert_eq!(MAX_GIF_BYTES, 10 * 1024 * 1024);
        // Worst-case decoded RAM stays bounded (~4.4 MB).
        let worst = MAX_FRAMES as u64 * MAX_FRAME_PX as u64 * MAX_FRAME_PX as u64 * 4;
        assert!(worst <= 5 * 1024 * 1024);
    }

    #[test]
    fn frame_index_walks_and_loops() {
        let d = delays(&[100, 200, 100]);
        let at = |ms| index_at(&d, Duration::from_millis(ms));
        assert_eq!(at(0), Some(0));
        assert_eq!(at(99), Some(0));
        assert_eq!(at(100), Some(1)); // boundary: next frame
        assert_eq!(at(299), Some(1));
        assert_eq!(at(300), Some(2));
        assert_eq!(at(399), Some(2));
        assert_eq!(at(400), Some(0)); // loop wraps
        assert_eq!(at(400 * 25 + 150), Some(1));
    }

    #[test]
    fn frame_index_degenerate_inputs() {
        let none: Vec<Duration> = vec![];
        assert_eq!(index_at(&none, Duration::ZERO), None);
        let zero = delays(&[0, 0]);
        assert_eq!(index_at(&zero, Duration::from_secs(5)), Some(0));
        let single = delays(&[50]);
        assert_eq!(index_at(&single, Duration::from_secs(60)), Some(0));
        // A zero-delay frame in the middle is skipped, not stuck on.
        let mixed = delays(&[100, 0, 100]);
        assert_eq!(index_at(&mixed, Duration::from_millis(100)), Some(2));
    }

    #[test]
    fn delay_clamping() {
        assert_eq!(clamp_delay_ms(0, 1), 100);
        assert_eq!(clamp_delay_ms(10, 1), 100);
        assert_eq!(clamp_delay_ms(19, 1), 100);
        assert_eq!(clamp_delay_ms(20, 1), 20);
        assert_eq!(clamp_delay_ms(100, 1), 100);
        assert_eq!(clamp_delay_ms(1, 0), 100); // zero denominator
        assert_eq!(clamp_delay_ms(200, 2), 100); // rational value
    }

    #[test]
    fn gif_header_check() {
        assert!(is_gif_header(b"GIF87a...."));
        assert!(is_gif_header(b"GIF89a...."));
        assert!(!is_gif_header(b"GIF8"));
        assert!(!is_gif_header(b"GIF80a...."));
        assert!(!is_gif_header(b"\x89PNG\r\n\x1a\n"));
        assert!(!is_gif_header(b""));
    }

    #[test]
    fn plain_file_name_guard() {
        assert!(is_plain_file_name("idle.gif"));
        assert!(!is_plain_file_name(""));
        assert!(!is_plain_file_name("."));
        assert!(!is_plain_file_name(".."));
        assert!(!is_plain_file_name("../tiny-notch.json"));
        assert!(!is_plain_file_name("..\\tiny-notch.json"));
        assert!(!is_plain_file_name("sub/idle.gif"));
        assert!(!is_plain_file_name("/etc/passwd"));
        assert!(!is_plain_file_name("C:\\idle.gif"));
    }
}
