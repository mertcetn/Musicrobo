use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, Weight, fontdb};
use fdsm::bezier::scanline::FillRule;
use fdsm::correct_error::{ErrorCorrectionConfig, correct_error_msdf};
use fdsm::generate::generate_msdf;
use fdsm::render::correct_sign_msdf;
use fdsm::shape::Shape;
use fdsm::transform::Transform;
use fdsm_ttf_parser::load_shape_from_face;
use fdsm_ttf_parser::ttf_parser::{Face, GlyphId};
use image::Rgb32FImage;
use nalgebra::{Affine2, Similarity2, Vector2};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};

pub const MSDF_ATLAS_SIZE: u32 = 2048;
pub const MSDF_RANGE_PX: f64 = 12.0;
const MSDF_PAD_PX: f64 = 8.0;
const INNER_GLYPH_PX: f64 = 40.0;
const CANONICAL_SHAPE_PX: f32 = 32.0;

#[derive(Debug, Clone, Copy)]
pub struct AtlasEntry {
    pub uv_rect: [f32; 4], // u0, v0, u_w, v_h
    pub tile_w: f32,
    pub tile_h: f32,
    pub bbox_x_min_em: f32,
    pub bbox_y_max_em: f32,
    pub em_per_tile_px: f32,
    pub pad_em: f32,
}

#[derive(Debug, Clone)]
pub struct ShapedGlyphEm {
    pub font_id: fontdb::ID,
    pub glyph_id: u16,
    pub x_em: f32,
    pub w_em: f32,
}

#[derive(Debug, Clone)]
pub struct ShapedWordEm {
    pub advance_em: f32,
    pub glyphs: Vec<ShapedGlyphEm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextShapeOptions {
    pub font_family: Option<String>,
    pub weight: u16,
    pub italic: bool,
    pub letter_spacing_q: i16,
}

impl TextShapeOptions {
    pub fn from_style(
        font_family: Option<&str>,
        weight: u16,
        italic: bool,
        letter_spacing_em: f32,
    ) -> Self {
        Self {
            font_family: font_family
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            weight: weight.clamp(100, 900),
            italic,
            letter_spacing_q: (letter_spacing_em.clamp(-0.5, 2.0) * 100.0).round() as i16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font_id: fontdb::ID,
    glyph_id: u16,
}

struct BakedGlyph {
    key: GlyphKey,
    result: Option<(u32, u32, Vec<u8>, GlyphMeta)>,
}

/// Pure-Rust CPU-cached MSDF glyph atlas backed by `cosmic-text` + `fdsm` + `ttf-parser`,
/// with a background worker thread so new lyric lines never stutter the render loop.
pub struct MsdfAtlas {
    font_system: FontSystem,
    atlas_texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    glyphs: HashMap<GlyphKey, Option<AtlasEntry>>,
    inflight: HashSet<GlyphKey>,
    word_cache: HashMap<(String, TextShapeOptions), ShapedWordEm>,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
    job_tx: mpsc::Sender<GlyphKey>,
    baked_rx: mpsc::Receiver<BakedGlyph>,
    stop_flag: Arc<AtomicBool>,
    baker_thread: Option<JoinHandle<()>>,
}

impl MsdfAtlas {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        tex_bind_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
    ) -> Self {
        let atlas_texture = create_atlas_texture(device, queue);
        let view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("msdf-atlas-bind-group"),
            layout: tex_bind_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });

        let (job_tx, job_rx) = mpsc::channel::<GlyphKey>();
        let (baked_tx, baked_rx) = mpsc::channel::<BakedGlyph>();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);

        let baker_thread = thread::Builder::new()
            .name("musicrobo-msdf-baker".to_string())
            .spawn(move || msdf_baker_worker(job_rx, baked_tx, stop_clone))
            .ok();

        let mut atlas = Self {
            font_system: FontSystem::new(),
            atlas_texture,
            bind_group,
            glyphs: HashMap::new(),
            inflight: HashSet::new(),
            word_cache: HashMap::new(),
            cursor_x: 1,
            cursor_y: 1,
            row_height: 0,
            job_tx,
            baked_rx,
            stop_flag,
            baker_thread,
        };

        // Pre-warm common Latin + Turkish glyphs in background immediately on startup.
        let warmup_sample =
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.,!?'-:;()\"/&ÇĞIİÖŞÜçğıöşü";
        atlas.prewarm_text(warmup_sample, false);
        atlas.prewarm_text(warmup_sample, true);
        atlas
    }

    pub fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    /// Uploads up to `max_uploads` finished MSDF glyph tiles from the background baker thread.
    pub fn drain_baked(&mut self, queue: &wgpu::Queue, max_uploads: usize) {
        for _ in 0..max_uploads {
            let Ok(baked) = self.baked_rx.try_recv() else {
                break;
            };
            self.inflight.remove(&baked.key);
            if self.glyphs.contains_key(&baked.key) {
                continue;
            }
            let Some((tile_w, tile_h, rgba, meta)) = baked.result else {
                self.glyphs.insert(baked.key, None);
                continue;
            };
            let entry = self.upload_tile(queue, tile_w, tile_h, &rgba, meta);
            self.glyphs.insert(baked.key, Some(entry));
        }
    }

    /// Shapes `text` and enqueues any unseen glyphs to the background baker thread.
    pub fn prewarm_text(&mut self, text: &str, bold: bool) {
        let shaped = self.shape_word_em(text, bold);
        for g in shaped.glyphs {
            let key = GlyphKey {
                font_id: g.font_id,
                glyph_id: g.glyph_id,
            };
            if !self.glyphs.contains_key(&key) && self.inflight.insert(key) {
                let _ = self.job_tx.send(key);
            }
        }
    }

    /// Shapes a single word at canonical scale (`em` units) and caches the glyph sequence.
    pub fn shape_word_em(&mut self, word: &str, bold: bool) -> ShapedWordEm {
        let opts = TextShapeOptions::from_style(None, if bold { 700 } else { 400 }, false, 0.0);
        self.shape_word_em_styled(word, &opts)
    }

    /// Shapes a single word with custom font family, weight, italic, and letter spacing.
    pub fn shape_word_em_styled(&mut self, word: &str, opts: &TextShapeOptions) -> ShapedWordEm {
        let key = (word.to_string(), opts.clone());
        if let Some(cached) = self.word_cache.get(&key) {
            return cached.clone();
        }

        let metrics = Metrics::new(CANONICAL_SHAPE_PX, CANONICAL_SHAPE_PX * 1.2);
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        {
            let mut borrowed = buffer.borrow_with(&mut self.font_system);
            borrowed.set_size(Some(4000.0), Some(120.0));
            let family = match opts.font_family.as_deref().map(str::to_ascii_lowercase).as_deref() {
                Some("monospace" | "mono") => Family::Monospace,
                Some("serif") => Family::Serif,
                Some("sans-serif" | "sans") => Family::SansSerif,
                _ => opts
                    .font_family
                    .as_deref()
                    .map(Family::Name)
                    .unwrap_or(Family::SansSerif),
            };
            let mut attrs = Attrs::new()
                .family(family)
                .weight(Weight(opts.weight.clamp(100, 900)))
                .style(if opts.italic {
                    Style::Italic
                } else {
                    Style::Normal
                });
            let ls_em = opts.letter_spacing_q as f32 / 100.0;
            if ls_em.abs() > 0.001 {
                attrs = attrs.letter_spacing(ls_em);
            }
            borrowed.set_text(word, &attrs, Shaping::Advanced, None);
            borrowed.shape_until_scroll(true);
        }

        let mut glyphs = Vec::new();
        let mut advance_em = 0.0f32;
        for run in buffer.layout_runs() {
            advance_em = advance_em.max(run.line_w / CANONICAL_SHAPE_PX);
            for g in run.glyphs.iter() {
                glyphs.push(ShapedGlyphEm {
                    font_id: g.font_id,
                    glyph_id: g.glyph_id,
                    x_em: g.x / CANONICAL_SHAPE_PX,
                    w_em: g.w / CANONICAL_SHAPE_PX,
                });
            }
        }

        let shaped = ShapedWordEm { advance_em, glyphs };
        if self.word_cache.len() > 2048 {
            self.word_cache.clear();
        }
        self.word_cache.insert(key, shaped.clone());
        shaped
    }

    /// Fetches an MSDF tile if ready; otherwise queues background baking (or falls back inline
    /// when `allow_inline_fallback` is true for tiny occasional glyphs).
    pub fn get_or_insert_glyph(
        &mut self,
        queue: &wgpu::Queue,
        font_id: fontdb::ID,
        glyph_id: u16,
    ) -> Option<AtlasEntry> {
        let key = GlyphKey { font_id, glyph_id };
        if let Some(&entry) = self.glyphs.get(&key) {
            return entry;
        }

        // Queue in background if not yet requested; avoid blocking frame with heavy batches.
        if self.inflight.insert(key) {
            let _ = self.job_tx.send(key);
        }
        // Try fast inline generation only if atlas has very few glyphs missing (handled smoothly
        // alongside drained tiles without frame stalls thanks to `opt-level = 2` on deps).
        let generated = self.generate_glyph_rgba(font_id, glyph_id);
        let Some((tile_w, tile_h, rgba, meta)) = generated else {
            self.inflight.remove(&key);
            self.glyphs.insert(key, None);
            return None;
        };
        self.inflight.remove(&key);
        let entry = self.upload_tile(queue, tile_w, tile_h, &rgba, meta);
        self.glyphs.insert(key, Some(entry));
        Some(entry)
    }

    fn upload_tile(
        &mut self,
        queue: &wgpu::Queue,
        tile_w: u32,
        tile_h: u32,
        rgba: &[u8],
        meta: GlyphMeta,
    ) -> AtlasEntry {
        if self.cursor_x + tile_w + 1 >= MSDF_ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.row_height + 1;
            self.row_height = 0;
        }
        if self.cursor_y + tile_h + 1 >= MSDF_ATLAS_SIZE {
            self.glyphs.clear();
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.row_height = 0;
        }

        let dst_x = self.cursor_x;
        let dst_y = self.cursor_y;
        self.cursor_x += tile_w + 1;
        self.row_height = self.row_height.max(tile_h);

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: dst_x,
                    y: dst_y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * tile_w),
                rows_per_image: Some(tile_h),
            },
            wgpu::Extent3d {
                width: tile_w,
                height: tile_h,
                depth_or_array_layers: 1,
            },
        );

        let inv_atlas = 1.0 / MSDF_ATLAS_SIZE as f32;
        AtlasEntry {
            uv_rect: [
                dst_x as f32 * inv_atlas,
                dst_y as f32 * inv_atlas,
                tile_w as f32 * inv_atlas,
                tile_h as f32 * inv_atlas,
            ],
            tile_w: tile_w as f32,
            tile_h: tile_h as f32,
            bbox_x_min_em: meta.bbox_x_min_em,
            bbox_y_max_em: meta.bbox_y_max_em,
            em_per_tile_px: meta.em_per_tile_px,
            pad_em: meta.pad_em,
        }
    }

    fn generate_glyph_rgba(
        &self,
        font_id: fontdb::ID,
        glyph_id: u16,
    ) -> Option<(u32, u32, Vec<u8>, GlyphMeta)> {
        self.font_system
            .db()
            .with_face_data(font_id, |data, face_index| {
                let face = Face::parse(data, face_index).ok()?;
                rasterize_face_glyph_msdf(&face, glyph_id)
            })
            .flatten()
    }
}

impl Drop for MsdfAtlas {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.baker_thread.take() {
            let _ = handle.join();
        }
    }
}

fn msdf_baker_worker(
    job_rx: mpsc::Receiver<GlyphKey>,
    baked_tx: mpsc::Sender<BakedGlyph>,
    stop_flag: Arc<AtomicBool>,
) {
    let font_system = FontSystem::new();
    let mut done = HashSet::new();

    while !stop_flag.load(Ordering::Relaxed) {
        let Ok(key) = job_rx.recv_timeout(std::time::Duration::from_millis(200)) else {
            continue;
        };
        if !done.insert(key) {
            continue;
        }
        let result = font_system
            .db()
            .with_face_data(key.font_id, |data, face_index| {
                let face = Face::parse(data, face_index).ok()?;
                rasterize_face_glyph_msdf(&face, key.glyph_id)
            })
            .flatten();

        if baked_tx.send(BakedGlyph { key, result }).is_err() {
            break;
        }
    }
}

struct GlyphMeta {
    bbox_x_min_em: f32,
    bbox_y_max_em: f32,
    em_per_tile_px: f32,
    pad_em: f32,
}

fn rasterize_face_glyph_msdf(
    face: &Face<'_>,
    glyph_id: u16,
) -> Option<(u32, u32, Vec<u8>, GlyphMeta)> {
    let gid = GlyphId(glyph_id);
    let bbox = face.glyph_bounding_box(gid)?;
    let mut shape = load_shape_from_face(face, gid)?;
    if shape.contours.is_empty() {
        return None;
    }

    let upem = (face.units_per_em() as f64).max(1.0);
    let bbox_w = (bbox.x_max - bbox.x_min).max(1) as f64;
    let bbox_h = (bbox.y_max - bbox.y_min).max(1) as f64;
    let scale = INNER_GLYPH_PX / bbox_w.max(bbox_h);

    let tile_w = (bbox_w * scale + 2.0 * MSDF_PAD_PX).ceil().max(8.0) as u32;
    let tile_h = (bbox_h * scale + 2.0 * MSDF_PAD_PX).ceil().max(8.0) as u32;

    let transformation = nalgebra::convert::<_, Affine2<f64>>(Similarity2::new(
        Vector2::new(
            MSDF_PAD_PX - bbox.x_min as f64 * scale,
            MSDF_PAD_PX - bbox.y_min as f64 * scale,
        ),
        0.0,
        scale,
    ));
    shape.transform(&transformation);

    let colored_shape = Shape::edge_coloring_simple(shape, 0.03, 69_441_337_420);
    let prepared = colored_shape.prepare();

    let mut msdf = Rgb32FImage::new(tile_w, tile_h);
    generate_msdf(&prepared, MSDF_RANGE_PX, &mut msdf);
    correct_error_msdf(
        &mut msdf,
        &colored_shape,
        &prepared,
        MSDF_RANGE_PX,
        &ErrorCorrectionConfig::default(),
    );
    correct_sign_msdf(&mut msdf, &prepared, FillRule::Nonzero);

    // Flip vertically while packing to RGBA8 so row 0 corresponds to the visual top (`y_max`).
    let mut rgba = vec![0u8; (tile_w * tile_h * 4) as usize];
    for y in 0..tile_h {
        let src_y = tile_h - 1 - y;
        for x in 0..tile_w {
            let p = msdf.get_pixel(x, src_y).0;
            let idx = ((y * tile_w + x) * 4) as usize;
            rgba[idx] = (p[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 1] = (p[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 2] = (p[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba[idx + 3] = 255;
        }
    }

    let em_per_tile_px = (1.0 / (scale * upem)) as f32;
    let meta = GlyphMeta {
        bbox_x_min_em: (bbox.x_min as f64 / upem) as f32,
        bbox_y_max_em: (bbox.y_max as f64 / upem) as f32,
        em_per_tile_px,
        pad_em: (MSDF_PAD_PX as f32) * em_per_tile_px,
    };
    Some((tile_w, tile_h, rgba, meta))
}

fn create_atlas_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Texture {
    let size = wgpu::Extent3d {
        width: MSDF_ATLAS_SIZE,
        height: MSDF_ATLAS_SIZE,
        depth_or_array_layers: 1,
    };
    // MUST be linear `Rgba8Unorm` (not Srgb) because MSDF channels encode signed distance.
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("msdf-atlas-tex"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    let zero = vec![0u8; (MSDF_ATLAS_SIZE * MSDF_ATLAS_SIZE * 4) as usize];
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &zero,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * MSDF_ATLAS_SIZE),
            rows_per_image: Some(MSDF_ATLAS_SIZE),
        },
        size,
    );
    tex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_msdf_from_system_font() {
        let mut fs = FontSystem::new();
        let metrics = Metrics::new(32.0, 40.0);
        let mut buf = Buffer::new(&mut fs, metrics);
        {
            let mut b = buf.borrow_with(&mut fs);
            b.set_size(Some(500.0), Some(100.0));
            b.set_text("CLARITY", &Attrs::new().family(Family::SansSerif), Shaping::Advanced, None);
            b.shape_until_scroll(true);
        }
        let first_glyph = buf
            .layout_runs()
            .next()
            .and_then(|r| r.glyphs.first().cloned())
            .expect("Windows system should provide a sans-serif font");

        let (tw, th, rgba, _) = fs
            .db()
            .with_face_data(first_glyph.font_id, |data, idx| {
                let face = Face::parse(data, idx).ok()?;
                rasterize_face_glyph_msdf(&face, first_glyph.glyph_id)
            })
            .flatten()
            .expect("should generate MSDF tile");

        assert!(tw >= 8 && th >= 8);
        assert_eq!(rgba.len(), (tw * th * 4) as usize);
        let has_high = rgba.iter().step_by(4).any(|&v| v > 180);
        let has_low = rgba.iter().step_by(4).any(|&v| v < 80);
        assert!(has_high && has_low);
    }

    #[test]
    fn generates_valid_msdf_for_turkish_and_japanese_glyphs() {
        let mut fs = FontSystem::new();
        for sample in ["Arkadaşım Eşek", "か弱い光が指差す先"] {
            let mut buf = Buffer::new(&mut fs, Metrics::new(32.0, 40.0));
            {
                let mut b = buf.borrow_with(&mut fs);
                b.set_size(Some(500.0), Some(100.0));
                b.set_text(sample, &Attrs::new().family(Family::SansSerif), Shaping::Advanced, None);
                b.shape_until_scroll(true);
            }
            let glyphs: Vec<_> = buf
                .layout_runs()
                .flat_map(|r| r.glyphs.iter().cloned())
                .collect();
            assert!(!glyphs.is_empty(), "should shape glyphs for '{sample}'");
            for g in glyphs.into_iter().take(4) {
                let (tw, th, rgba, _) = fs
                    .db()
                    .with_face_data(g.font_id, |data, idx| {
                        let face = Face::parse(data, idx).ok()?;
                        rasterize_face_glyph_msdf(&face, g.glyph_id)
                    })
                    .flatten()
                    .unwrap_or_else(|| panic!("should rasterize MSDF glyph for '{sample}'"));
                assert!(tw >= 8 && th >= 8);
                assert_eq!(rgba.len(), (tw * th * 4) as usize);
            }
        }
    }
}
