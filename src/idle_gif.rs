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
        if self.frames.is_empty() || self.total.is_zero() {
            return self.frames.first().map(|(t, _)| t);
        }
        let mut t = Duration::from_nanos((elapsed.as_nanos() % self.total.as_nanos()) as u64);
        for (tex, delay) in &self.frames {
            if t < *delay {
                return Some(tex);
            }
            t -= *delay;
        }
        self.frames.last().map(|(t, _)| t)
    }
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
        // GIF delays are in hundredths; browsers clamp tiny
        // delays to ~100ms, do the same so it does not spin.
        let (num, den) = frame.delay().numer_denom_ms();
        let mut ms = if den == 0 { 100 } else { num / den };
        if ms < 20 {
            ms = 100;
        }
        let delay = Duration::from_millis(ms as u64);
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
    // Header check: GIF87a / GIF89a.
    if bytes.len() < 6 || &bytes[..4] != b"GIF8" {
        return Err("That file is not a GIF".into());
    }
    let dir = crate::config::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = "idle.gif".to_string();
    std::fs::write(dir.join(&name), &bytes).map_err(|e| e.to_string())?;
    Ok(name)
}

pub fn remove_idle_gif(name: &str) {
    if !name.is_empty() {
        if let Err(e) = std::fs::remove_file(crate::config::config_dir().join(name)) {
            crate::log::warn(&format!("idle gif delete failed: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn caps_are_sane() {
        assert_eq!(super::MAX_FRAMES, 120);
        assert!(super::MAX_GIF_BYTES <= 10 * 1024 * 1024);
    }
}
