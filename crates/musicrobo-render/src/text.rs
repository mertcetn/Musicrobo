use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};

/// Horizontal alignment for rasterized UI labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// CPU-cached `cosmic-text` rasterizer producing premultiplied RGBA8 label textures.
pub struct TextRasterizer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    preferred_ui_font: Option<String>,
}

impl Default for TextRasterizer {
    fn default() -> Self {
        Self::new()
    }
}

/// Layout and styling options for rasterizing a UI label.
#[derive(Debug, Clone, Copy)]
pub struct LabelSpec {
    pub width: u32,
    pub height: u32,
    pub font_size: f32,
    pub weight: u16,
    pub letter_spacing_em: f32,
    pub line_height_mult: f32,
    pub monospace: bool,
    pub single_line: bool,
    pub color_rgba: [u8; 4],
    pub align: TextAlign,
}

impl TextRasterizer {
    pub fn new() -> Self {
        let font_system = FontSystem::new();
        let preferred_ui_font = detect_preferred_ui_font(&font_system);
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            preferred_ui_font,
        }
    }

    /// Measures the single-line rendered pixel width of `text` without rasterizing glyphs.
    pub fn measure_single_line_width(
        &mut self,
        text: &str,
        font_size: f32,
        weight: u16,
        letter_spacing_em: f32,
    ) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let metrics = Metrics::new(font_size, (font_size * 1.2).ceil());
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        {
            let mut borrowed = buffer.borrow_with(&mut self.font_system);
            borrowed.set_size(Some(4096.0), Some((font_size * 2.0).ceil()));
            borrowed.set_wrap(Wrap::None);
            let family = if let Some(ref name) = self.preferred_ui_font {
                Family::Name(name.as_str())
            } else {
                Family::SansSerif
            };
            let mut attrs = Attrs::new()
                .family(family)
                .weight(Weight(weight.clamp(100, 900)));
            if letter_spacing_em.abs() > 1e-4 {
                attrs = attrs.letter_spacing(letter_spacing_em);
            }
            borrowed.set_text(text, &attrs, Shaping::Advanced, None);
            borrowed.shape_until_scroll(true);
        }
        buffer
            .layout_runs()
            .map(|r| r.line_w)
            .fold(0.0f32, f32::max)
    }

    /// Shapes and rasterizes a single or wrapped label into premultiplied RGBA8 pixels.
    pub fn rasterize(&mut self, text: &str, spec: LabelSpec) -> Vec<u8> {
        let w = spec.width.max(1) as usize;
        let h = spec.height.max(1) as usize;
        let mut pixels = vec![0u8; w * h * 4];
        if text.is_empty() {
            return pixels;
        }

        let lh_mult = if spec.line_height_mult > 0.5 {
            spec.line_height_mult
        } else {
            1.25
        };
        let metrics = Metrics::new(spec.font_size, (spec.font_size * lh_mult).ceil());
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        {
            let mut borrowed = buffer.borrow_with(&mut self.font_system);
            borrowed.set_size(Some(w as f32), Some(h as f32));
            if spec.single_line {
                borrowed.set_wrap(Wrap::None);
            }
            let family = if spec.monospace {
                Family::Monospace
            } else if let Some(ref name) = self.preferred_ui_font {
                Family::Name(name.as_str())
            } else {
                Family::SansSerif
            };
            let mut attrs = Attrs::new()
                .family(family)
                .weight(Weight(spec.weight.clamp(100, 900)));
            if spec.letter_spacing_em.abs() > 1e-4 {
                attrs = attrs.letter_spacing(spec.letter_spacing_em);
            }
            let align = match spec.align {
                TextAlign::Left => Some(Align::Left),
                TextAlign::Center => Some(Align::Center),
                TextAlign::Right => Some(Align::Right),
            };
            borrowed.set_text(text, &attrs, Shaping::Advanced, align);
            borrowed.shape_until_scroll(true);
        }

        let text_color = Color::rgba(
            spec.color_rgba[0],
            spec.color_rgba[1],
            spec.color_rgba[2],
            spec.color_rgba[3],
        );
        buffer.draw(
            &mut self.font_system,
            &mut self.swash_cache,
            text_color,
            |x, y, rw, rh, c| {
                let ca = c.a();
                if ca == 0 || rw == 0 || rh == 0 {
                    return;
                }
                // Premultiply RGB by alpha for direct GPU blending.
                let a_norm = ca as f32 / 255.0;
                let pr = ((c.r() as f32) * a_norm).round().clamp(0.0, 255.0) as u8;
                let pg = ((c.g() as f32) * a_norm).round().clamp(0.0, 255.0) as u8;
                let pb = ((c.b() as f32) * a_norm).round().clamp(0.0, 255.0) as u8;

                for dy in 0..rh as i32 {
                    let py = y + dy;
                    if py < 0 || py >= h as i32 {
                        continue;
                    }
                    for dx in 0..rw as i32 {
                        let px = x + dx;
                        if px < 0 || px >= w as i32 {
                            continue;
                        }
                        let idx = ((py as usize) * w + (px as usize)) * 4;
                        // Porter-Duff source-over premultiplied blend for overlapping glyphs.
                        let inv_a = 1.0 - a_norm;
                        pixels[idx] = pr.saturating_add((pixels[idx] as f32 * inv_a) as u8);
                        pixels[idx + 1] = pg.saturating_add((pixels[idx + 1] as f32 * inv_a) as u8);
                        pixels[idx + 2] = pb.saturating_add((pixels[idx + 2] as f32 * inv_a) as u8);
                        pixels[idx + 3] = ca.saturating_add((pixels[idx + 3] as f32 * inv_a) as u8);
                    }
                }
            },
        );

        pixels
    }
}

fn detect_preferred_ui_font(font_system: &FontSystem) -> Option<String> {
    let mut has_inter = false;
    let mut segoe_var: Option<String> = None;
    for face in font_system.db().faces() {
        for (fam, _) in &face.families {
            if fam.eq_ignore_ascii_case("Inter") {
                has_inter = true;
            } else if segoe_var.is_none()
                && fam.to_ascii_lowercase().starts_with("segoe ui variable")
            {
                segoe_var = Some(fam.clone());
            }
        }
    }
    if has_inter {
        Some("Inter".to_string())
    } else {
        segoe_var
    }
}
