use image::imageops::FilterType;

/// Decoded RGBA8 album artwork plus extracted primary/secondary accent colors.
#[derive(Debug, Clone)]
pub struct DecodedAlbumArt {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub primary_rgb: [f32; 3],
    pub secondary_rgb: [f32; 3],
}

/// Decodes encoded thumbnail bytes, scales down to at most `256x256` for low VRAM,
/// and extracts vibrant primary & secondary accent colors.
pub fn decode_album_art_and_palette(bytes: &[u8]) -> Result<DecodedAlbumArt, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Failed to decode album art image: {e}"))?;
    let resized = if img.width() > 256 || img.height() > 256 {
        img.resize(256, 256, FilterType::Triangle)
    } else {
        img
    };
    let rgba_img = resized.to_rgba8();
    let (width, height) = rgba_img.dimensions();
    let rgba = rgba_img.into_raw();

    let (primary_rgb, secondary_rgb) = extract_palette(&rgba);
    Ok(DecodedAlbumArt {
        width,
        height,
        rgba,
        primary_rgb,
        secondary_rgb,
    })
}

/// Extracts dominant vibrant primary and secondary colors from an RGBA8 buffer.
pub fn extract_palette(rgba: &[u8]) -> ([f32; 3], [f32; 3]) {
    // 12-hue-bucket accumulator weighted by chroma & mid-brightness.
    const BUCKETS: usize = 12;
    let mut weight_sum = [0.0f32; BUCKETS];
    let mut r_sum = [0.0f32; BUCKETS];
    let mut g_sum = [0.0f32; BUCKETS];
    let mut b_sum = [0.0f32; BUCKETS];

    // Sample every 4th pixel for speed (<0.2ms on 256x256).
    for px in rgba.as_chunks::<4>().0.iter().step_by(4) {
        if px[3] < 128 {
            continue;
        }
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let b = px[2] as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        if max < 0.16 || (min > 0.88 && delta < 0.08) {
            continue;
        }
        let sat = if max > 0.0 { delta / max } else { 0.0 };
        let hue = if delta < 1e-4 {
            0.0
        } else if (max - r).abs() < 1e-5 {
            ((g - b) / delta).rem_euclid(6.0) / 6.0
        } else if (max - g).abs() < 1e-5 {
            ((b - r) / delta + 2.0) / 6.0
        } else {
            ((r - g) / delta + 4.0) / 6.0
        };

        let bucket = ((hue * BUCKETS as f32) as usize).min(BUCKETS - 1);
        let weight = 0.2 + sat * sat * 2.5 + max * 0.5;
        weight_sum[bucket] += weight;
        r_sum[bucket] += r * weight;
        g_sum[bucket] += g * weight;
        b_sum[bucket] += b * weight;
    }

    let mut ranked: Vec<(usize, f32)> = weight_sum
        .iter()
        .enumerate()
        .filter(|&(_, &w)| w > 0.0)
        .map(|(i, &w)| (i, w))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    let default_primary = [0.24, 0.84, 0.96];
    let default_secondary = [0.78, 0.98, 0.92];

    let primary = ranked
        .first()
        .map(|&(idx, w)| boost_vibrancy([r_sum[idx] / w, g_sum[idx] / w, b_sum[idx] / w]))
        .unwrap_or(default_primary);

    let secondary = ranked
        .iter()
        .skip(1)
        .find(|&&(idx, _)| {
            let dist = ((idx as i32 - ranked[0].0 as i32).abs()).min(BUCKETS as i32 - (idx as i32 - ranked[0].0 as i32).abs());
            dist >= 2
        })
        .map(|&(idx, w)| boost_vibrancy([r_sum[idx] / w, g_sum[idx] / w, b_sum[idx] / w]))
        .unwrap_or_else(|| [
            (primary[0] * 0.45 + 0.55).min(1.0),
            (primary[1] * 0.45 + 0.55).min(1.0),
            (primary[2] * 0.45 + 0.55).min(1.0),
        ]);

    let _ = default_secondary;
    (primary, secondary)
}

fn boost_vibrancy(rgb: [f32; 3]) -> [f32; 3] {
    let max = rgb[0].max(rgb[1]).max(rgb[2]).max(0.01);
    let scale = if max < 0.65 { 0.72 / max } else { 1.0 };
    [
        (rgb[0] * scale).clamp(0.08, 1.0),
        (rgb[1] * scale).clamp(0.08, 1.0),
        (rgb[2] * scale).clamp(0.08, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_dominant_color_from_solid_rgba() {
        let mut rgba = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..(64 * 64) {
            rgba.extend_from_slice(&[240, 60, 40, 255]);
        }
        let (primary, _) = extract_palette(&rgba);
        assert!(primary[0] > primary[1] && primary[0] > primary[2]);
    }
}
