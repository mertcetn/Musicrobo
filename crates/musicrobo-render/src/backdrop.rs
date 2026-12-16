use image::imageops::FilterType;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Caches a downsampled `Fill`-cropped copy of the user's static Windows wallpaper so repeated
/// backdrop samples across drags/updates do not re-decode full 4K images from disk.
#[derive(Debug, Default)]
pub struct StaticWallpaperCache {
    cached_path: Option<PathBuf>,
    cached_mtime: Option<SystemTime>,
    cached_monitor: (u32, u32),
    cached_downsample: u32,
    scaled_w: u32,
    scaled_h: u32,
    scaled_rgba: Vec<u8>,
}

impl StaticWallpaperCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the cached downsampled wallpaper RGBA buffer if loaded.
    pub fn full_wallpaper_rgba(&self) -> Option<&[u8]> {
        if self.scaled_rgba.is_empty() {
            None
        } else {
            Some(&self.scaled_rgba)
        }
    }

    /// Samples a padded monitor-local rectangle `(x, y, w, h)` from the static wallpaper at
    /// `1 / downsample` resolution, clamping out-of-bounds pixels to the monitor edges.
    pub fn sample_padded_rect(
        &mut self,
        wallpaper_path: Option<&Path>,
        monitor_size: (u32, u32),
        padded_local_rect: (i32, i32, u32, u32),
        downsample: u32,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let path = wallpaper_path?;
        if monitor_size.0 == 0
            || monitor_size.1 == 0
            || padded_local_rect.2 == 0
            || padded_local_rect.3 == 0
        {
            return None;
        }
        let scale = downsample.max(1);
        let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();

        let needs_reload = self.cached_path.as_deref() != Some(path)
            || self.cached_mtime != mtime
            || self.cached_monitor != monitor_size
            || self.cached_downsample != scale
            || self.scaled_rgba.is_empty();

        if needs_reload {
            self.load_scaled_wallpaper(path, mtime, monitor_size, scale)?;
        }

        let (rx, ry, rw, rh) = padded_local_rect;
        let out_w = rw.div_ceil(scale).max(1);
        let out_h = rh.div_ceil(scale).max(1);
        let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
        let sw = self.scaled_w as i32;
        let sh = self.scaled_h as i32;

        for oy in 0..out_h {
            let ly = (ry + (oy * scale) as i32) / (scale as i32);
            let sy = ly.clamp(0, sh - 1) as usize;
            let row_off = sy * (self.scaled_w as usize) * 4;
            for ox in 0..out_w {
                let lx = (rx + (ox * scale) as i32) / (scale as i32);
                let sx = lx.clamp(0, sw - 1) as usize;
                let src = row_off + sx * 4;
                let dst = ((oy as usize) * (out_w as usize) + (ox as usize)) * 4;
                out[dst..dst + 4].copy_from_slice(&self.scaled_rgba[src..src + 4]);
            }
        }

        Some((out_w, out_h, out))
    }

    fn load_scaled_wallpaper(
        &mut self,
        path: &Path,
        mtime: Option<SystemTime>,
        monitor_size: (u32, u32),
        downsample: u32,
    ) -> Option<()> {
        let img = image::open(path).ok()?.to_rgba8();
        let (src_w, src_h) = img.dimensions();
        if src_w == 0 || src_h == 0 {
            return None;
        }

        let target_w = monitor_size.0.div_ceil(downsample).max(32);
        let target_h = monitor_size.1.div_ceil(downsample).max(32);

        // Windows default wallpaper "Fill" behavior: scale preserving aspect ratio to cover
        // target dimensions, then center-crop.
        let src_aspect = src_w as f32 / src_h as f32;
        let dst_aspect = target_w as f32 / target_h as f32;
        let (resize_w, resize_h) = if src_aspect > dst_aspect {
            let w = ((target_h as f32) * src_aspect).round().max(target_w as f32) as u32;
            (w, target_h)
        } else {
            let h = ((target_w as f32) / src_aspect).round().max(target_h as f32) as u32;
            (target_w, h)
        };

        let resized = image::imageops::resize(&img, resize_w, resize_h, FilterType::Triangle);
        let crop_x = (resize_w.saturating_sub(target_w)) / 2;
        let crop_y = (resize_h.saturating_sub(target_h)) / 2;
        let cropped = image::imageops::crop_imm(&resized, crop_x, crop_y, target_w, target_h)
            .to_image();

        self.cached_path = Some(path.to_path_buf());
        self.cached_mtime = mtime;
        self.cached_monitor = monitor_size;
        self.cached_downsample = downsample;
        self.scaled_w = target_w;
        self.scaled_h = target_h;
        self.scaled_rgba = cropped.into_raw();
        Some(())
    }
}

/// Applies a separable 2-pass Gaussian blur (`sigma`) + W3C CSS `saturate(saturation)` filter to a
/// padded RGBA8 buffer, then strips `(pad_x, pad_y)` from each border so no edge darkening bleeds
/// into the final cropped backdrop.
pub fn blur_and_saturate_backdrop(
    padded_rgba: &[u8],
    padded_w: u32,
    padded_h: u32,
    pad_x: u32,
    pad_y: u32,
    sigma: f32,
    saturation: f32,
) -> (u32, u32, Vec<u8>) {
    if padded_w == 0 || padded_h == 0 || padded_rgba.len() < (padded_w * padded_h * 4) as usize {
        return (1, 1, vec![28, 52, 138, 255]);
    }

    let pw = padded_w as usize;
    let ph = padded_h as usize;
    let px_crop = (pad_x as usize).min(pw.saturating_sub(1) / 2);
    let py_crop = (pad_y as usize).min(ph.saturating_sub(1) / 2);
    let out_w = (pw - px_crop * 2).max(1);
    let out_h = (ph - py_crop * 2).max(1);

    let sigma = sigma.max(0.25);
    let radius = ((sigma * 2.5).ceil() as isize).clamp(1, 32);
    let kernel_len = (radius * 2 + 1) as usize;
    let mut weights = Vec::with_capacity(kernel_len);
    let inv_two_sigma2 = 1.0 / (2.0 * sigma * sigma);
    let mut weight_sum = 0.0f32;
    for k in -radius..=radius {
        let w = (-(k * k) as f32 * inv_two_sigma2).exp();
        weights.push(w);
        weight_sum += w;
    }
    for w in &mut weights {
        *w /= weight_sum;
    }

    // Horizontal pass into floating-point RGB buffer.
    let mut horiz = vec![[0.0f32; 3]; pw * ph];
    for y in 0..ph {
        let row = y * pw;
        for x in 0..pw {
            let mut acc = [0.0f32; 3];
            for (ki, k) in (-radius..=radius).enumerate() {
                let sx = (x as isize + k).clamp(0, pw as isize - 1) as usize;
                let src = (row + sx) * 4;
                let w = weights[ki];
                acc[0] += padded_rgba[src] as f32 * w;
                acc[1] += padded_rgba[src + 1] as f32 * w;
                acc[2] += padded_rgba[src + 2] as f32 * w;
            }
            horiz[row + x] = acc;
        }
    }

    // Vertical pass + W3C CSS saturate(S) matrix (Rec.709 luminance weights) directly on cropped ROI.
    let sat = saturation.max(0.0);
    let s00 = 0.2126 + 0.7874 * sat;
    let s01 = 0.7152 - 0.7152 * sat;
    let s02 = 0.0722 - 0.0722 * sat;
    let s10 = 0.2126 - 0.2126 * sat;
    let s11 = 0.7152 + 0.2848 * sat;
    let s12 = 0.0722 - 0.0722 * sat;
    let s20 = 0.2126 - 0.2126 * sat;
    let s21 = 0.7152 - 0.7152 * sat;
    let s22 = 0.0722 + 0.9278 * sat;

    let mut out = vec![0u8; out_w * out_h * 4];
    for oy in 0..out_h {
        let y = oy + py_crop;
        for ox in 0..out_w {
            let x = ox + px_crop;
            let mut acc = [0.0f32; 3];
            for (ki, k) in (-radius..=radius).enumerate() {
                let sy = (y as isize + k).clamp(0, ph as isize - 1) as usize;
                let w = weights[ki];
                let px = horiz[sy * pw + x];
                acc[0] += px[0] * w;
                acc[1] += px[1] * w;
                acc[2] += px[2] * w;
            }

            let r = (s00 * acc[0] + s01 * acc[1] + s02 * acc[2])
                .round()
                .clamp(0.0, 255.0) as u8;
            let g = (s10 * acc[0] + s11 * acc[1] + s12 * acc[2])
                .round()
                .clamp(0.0, 255.0) as u8;
            let b = (s20 * acc[0] + s21 * acc[1] + s22 * acc[2])
                .round()
                .clamp(0.0, 255.0) as u8;

            let dst = (oy * out_w + ox) * 4;
            out[dst] = r;
            out[dst + 1] = g;
            out[dst + 2] = b;
            out[dst + 3] = 255;
        }
    }

    (out_w as u32, out_h as u32, out)
}

/// Generates a soft ambient frosted backdrop seeded by `base_rgb` when no wallpaper image is readable.
pub fn fallback_glass_backdrop(width: u32, height: u32, base_rgb: [u8; 3]) -> Vec<u8> {
    let w = width.max(1);
    let h = height.max(1);
    let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
    // Lift near-black desktop backgrounds slightly so glass frost still reads smoothly.
    let br = (base_rgb[0] as f32).max(24.0);
    let bg = (base_rgb[1] as f32).max(46.0);
    let bb = (base_rgb[2] as f32).max(116.0);

    for y in 0..h {
        let v = if h > 1 { y as f32 / (h - 1) as f32 } else { 0.5 };
        for x in 0..w {
            let u = if w > 1 { x as f32 / (w - 1) as f32 } else { 0.5 };
            let glow = (-((u - 0.18).powi(2) * 3.0 + (v - 0.8).powi(2) * 2.5)).exp() * 0.45;
            let r = (br * (0.85 + 0.35 * v) + 56.0 * glow).clamp(0.0, 255.0) as u8;
            let g = (bg * (0.88 + 0.30 * u) + 120.0 * glow).clamp(0.0, 255.0) as u8;
            let b = (bb * (0.90 + 0.25 * (1.0 - u)) + 90.0 * glow).clamp(0.0, 255.0) as u8;
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            out[idx] = r;
            out[idx + 1] = g;
            out[idx + 2] = b;
            out[idx + 3] = 255;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{blur_and_saturate_backdrop, fallback_glass_backdrop};

    #[test]
    fn blur_and_saturate_preserves_cropped_dimensions_and_neutral_gray() {
        let pw = 24u32;
        let ph = 18u32;
        let mut src = vec![0u8; (pw * ph * 4) as usize];
        for px in src.chunks_exact_mut(4) {
            px[0] = 128;
            px[1] = 128;
            px[2] = 128;
            px[3] = 255;
        }

        let (ow, oh, out) = blur_and_saturate_backdrop(&src, pw, ph, 4, 3, 2.5, 1.5);
        assert_eq!((ow, oh), (16, 12));
        assert_eq!(out.len(), 16 * 12 * 4);
        for px in out.chunks_exact(4) {
            assert!((px[0] as i32 - 128).abs() <= 1);
            assert!((px[1] as i32 - 128).abs() <= 1);
            assert!((px[2] as i32 - 128).abs() <= 1);
            assert_eq!(px[3], 255);
        }
    }

    #[test]
    fn blur_smooths_sharp_step_and_saturate_boosts_chroma() {
        let pw = 28u32;
        let ph = 20u32;
        let mut src = vec![0u8; (pw * ph * 4) as usize];
        for y in 0..ph {
            for x in 0..pw {
                let idx = ((y * pw + x) * 4) as usize;
                if x < pw / 2 {
                    src[idx] = 60;
                    src[idx + 1] = 100;
                    src[idx + 2] = 200;
                } else {
                    src[idx] = 180;
                    src[idx + 1] = 120;
                    src[idx + 2] = 90;
                }
                src[idx + 3] = 255;
            }
        }

        let (ow, oh, out) = blur_and_saturate_backdrop(&src, pw, ph, 4, 4, 3.0, 1.5);
        assert_eq!((ow, oh), (20, 12));
        // Middle pixel at step boundary should blend smoothly between left and right halves.
        let mid_l = ((6 * ow + 8) * 4) as usize;
        let mid_c = ((6 * ow + 10) * 4) as usize;
        let mid_r = ((6 * ow + 12) * 4) as usize;
        assert!(out[mid_l] < out[mid_c] && out[mid_c] < out[mid_r]);

        // Left-most cropped pixel is saturated: (b - r) should exceed original (200 - 60 = 140) or clamp cleanly.
        let far_l = ((6 * ow) * 4) as usize;
        assert!(out[far_l + 2] > out[far_l] + 140);
    }

    #[test]
    fn fallback_backdrop_fills_opaque_rgba() {
        let buf = fallback_glass_backdrop(20, 10, [10, 20, 40]);
        assert_eq!(buf.len(), 20 * 10 * 4);
        assert!(buf.chunks_exact(4).all(|px| px[3] == 255));
    }
}
