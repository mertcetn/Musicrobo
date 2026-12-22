use kurbo::{BezPath, ParamCurve, ParamCurveArclen, ParamCurveDeriv, PathEl, PathSeg, Point, Rect, Shape};
use musicrobo_core::{CustomShapeDef, ShapeAspectMode, ShapeMode};
use std::f64::consts::{PI, TAU};
use usvg::tiny_skia_path::PathSegment;

pub const SHAPE_SAMPLE_COUNT: usize = 64;
pub const SHAPE_CONTOUR_COUNT: usize = 128;
const SVG_RASTER_DIM: u32 = 512;

#[derive(Debug, Clone)]
pub struct RasterizedSvg {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub extent: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContourSegment {
    pub ax: f32,
    pub ay: f32,
    pub bx: f32,
    pub by: f32,
    pub color: Option<[f32; 3]>,
}

/// Normalized visualizer path geometry sampled for instanced GPU rendering.
#[derive(Debug, Clone)]
pub struct ShapeSampleSet {
    pub samples: Vec<[f32; 4]>,
    pub sample_subpaths: Vec<(usize, usize, bool)>,
    pub contours: Vec<ContourSegment>,
    pub closed: bool,
    pub show_contour: bool,
    pub is_linear_wave: bool,
    pub svg_artwork: Option<RasterizedSvg>,
}

struct SubpathInfo {
    segments: Vec<PathSeg>,
    cumulative: Vec<f64>,
    arclen: f64,
    closed: bool,
    color: Option<[f32; 3]>,
}

impl ShapeSampleSet {
    pub fn from_style(
        mode: ShapeMode,
        custom: &CustomShapeDef,
        bar_count: u32,
        inner_radius_ratio: f32,
    ) -> Result<Self, String> {
        let bars = bar_count.clamp(16, 128) as usize;
        let max_contours = custom.max_contours.clamp(32, 256) as usize;
        let rot_rad = (custom.rotation_deg as f64).to_radians();

        if mode == ShapeMode::LinearWave {
            return Ok(Self::linear_wave(bars, rot_rad));
        }

        if mode == ShapeMode::CustomSvg {
            let trimmed = custom.svg_path_or_doc.trim();
            if trimmed.starts_with('<') {
                return sample_svg_doc(trimmed, custom, bars, max_contours, rot_rad);
            }
        }

        let (raw_path, force_closed, show_contour) = match mode {
            ShapeMode::RadialCircle => (
                circle_bezpath(inner_radius_ratio.clamp(0.18, 0.65) as f64),
                true,
                true,
            ),
            ShapeMode::LinearWave => unreachable!(),
            ShapeMode::StarPolygon => (star_bezpath(5, 0.72, 0.34), true, true),
            ShapeMode::Heart => (heart_bezpath()?, true, true),
            ShapeMode::Hexagon => (regular_polygon_bezpath(6, 0.68), true, true),
            ShapeMode::CustomSvg => {
                let (p, inferred_closed) = parse_custom_bezpath(custom)?;
                (p, custom.closed || inferred_closed, custom.show_contour)
            }
        };

        let path = if rot_rad.abs() > 1e-6 {
            kurbo::Affine::rotate(rot_rad) * &raw_path
        } else {
            raw_path
        };

        sample_colored_bezpaths(
            &[(path, force_closed, None)],
            force_closed,
            show_contour,
            false,
            bars,
            max_contours,
        )
    }

    fn linear_wave(bars: usize, rot_rad: f64) -> Self {
        let cos_r = rot_rad.cos() as f32;
        let sin_r = rot_rad.sin() as f32;
        let rotate_pt = |x: f32, y: f32| -> (f32, f32) {
            (x * cos_r - y * sin_r, x * sin_r + y * cos_r)
        };

        let mut samples = Vec::with_capacity(bars);
        for i in 0..bars {
            let t = if bars > 1 {
                i as f32 / (bars - 1) as f32
            } else {
                0.5
            };
            let (px, py) = rotate_pt(-0.88 + t * 1.76, 0.0);
            let (nx, ny) = rotate_pt(0.0, -1.0);
            samples.push([px, py, nx, ny]);
        }
        let mut contours = Vec::with_capacity(bars.saturating_sub(1));
        for i in 0..bars.saturating_sub(1) {
            let a = samples[i];
            let b = samples[i + 1];
            contours.push(ContourSegment {
                ax: a[0],
                ay: a[1],
                bx: b[0],
                by: b[1],
                color: None,
            });
        }
        Self {
            samples,
            sample_subpaths: vec![(0, bars, false)],
            contours,
            closed: false,
            show_contour: true,
            is_linear_wave: true,
            svg_artwork: None,
        }
    }
}

fn circle_bezpath(radius: f64) -> BezPath {
    let mut path = BezPath::new();
    let steps = 64;
    for i in 0..steps {
        let a = (i as f64 / steps as f64) * TAU - PI * 0.5;
        let pt = Point::new(a.cos() * radius, a.sin() * radius);
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    path.close_path();
    path
}

fn regular_polygon_bezpath(sides: usize, radius: f64) -> BezPath {
    let mut path = BezPath::new();
    for i in 0..sides {
        let a = (i as f64 / sides as f64) * TAU - PI * 0.5;
        let pt = Point::new(a.cos() * radius, a.sin() * radius);
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    path.close_path();
    path
}

fn star_bezpath(points: usize, outer_r: f64, inner_r: f64) -> BezPath {
    let mut path = BezPath::new();
    let total = points * 2;
    for i in 0..total {
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        let a = (i as f64 / total as f64) * TAU - PI * 0.5;
        let pt = Point::new(a.cos() * r, a.sin() * r);
        if i == 0 {
            path.move_to(pt);
        } else {
            path.line_to(pt);
        }
    }
    path.close_path();
    path
}

fn heart_bezpath() -> Result<BezPath, String> {
    let d = "M 50 86 C 22 66 8 46 8 29 C 8 15 19 6 32 6 C 41 6 47 11 50 18 C 53 11 59 6 68 6 C 81 6 92 15 92 29 C 92 46 78 66 50 86 Z";
    let raw = BezPath::from_svg(d).map_err(|e| format!("Invalid builtin heart path: {e}"))?;
    normalize_bezpath(&raw, 0.66, ShapeAspectMode::Fit)
}

fn parse_custom_bezpath(custom: &CustomShapeDef) -> Result<(BezPath, bool), String> {
    let scale_factor = if custom.scale.is_finite() && custom.scale > 0.0 {
        (custom.scale as f64).clamp(0.35, 2.5)
    } else {
        1.0
    };
    let target_extent = 0.80 * scale_factor;

    let trimmed = custom.svg_path_or_doc.trim();
    if trimmed.is_empty() {
        if custom.control_points.len() >= 2 {
            let path = catmull_rom_bezpath(&custom.control_points, custom.closed);
            let norm = normalize_bezpath(&path, target_extent, custom.aspect_mode)?;
            return Ok((norm, custom.closed));
        }
        return Err("Custom shape has neither SVG path data nor control points".to_string());
    }

    let raw = BezPath::from_svg(trimmed).map_err(|e| format!("Invalid SVG path data: {e}"))?;
    if raw.elements().is_empty() {
        return Err("SVG path data is empty".to_string());
    }
    let has_close = raw
        .elements()
        .iter()
        .any(|el| matches!(el, PathEl::ClosePath));

    let mut path = raw;
    if custom.closed
        && !has_close
        && matches!(path.elements().first(), Some(PathEl::MoveTo(_)))
        && !matches!(path.elements().last(), Some(PathEl::ClosePath))
    {
        path.close_path();
    }
    let norm = normalize_bezpath(&path, target_extent, custom.aspect_mode)?;
    Ok((norm, custom.closed || has_close))
}

fn sample_svg_doc(
    svg_doc: &str,
    custom: &CustomShapeDef,
    bars: usize,
    max_contours: usize,
    rot_rad: f64,
) -> Result<ShapeSampleSet, String> {
    let tree = usvg::Tree::from_str(
        svg_doc,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .map_err(|e| format!("Failed to parse SVG document: {e}"))?;

    let mut raw_paths: Vec<(BezPath, bool, Option<[f32; 3]>)> = Vec::new();
    collect_usvg_group(tree.root(), &mut raw_paths, true);
    if raw_paths.is_empty() {
        collect_usvg_group(tree.root(), &mut raw_paths, false);
    }
    if raw_paths.is_empty() {
        return Err("SVG document contains no drawable vector path".to_string());
    }

    let mut combined_bbox: Option<Rect> = None;
    for (p, _, _) in &raw_paths {
        let b = p.bounding_box();
        combined_bbox = Some(match combined_bbox {
            Some(acc) => acc.union(b),
            None => b,
        });
    }
    let bbox = combined_bbox.ok_or_else(|| "Shape bounding box is empty".to_string())?;

    let scale_factor = if custom.scale.is_finite() && custom.scale > 0.0 {
        (custom.scale as f64).clamp(0.35, 2.5)
    } else {
        1.0
    };
    let target_half_extent = 0.80 * scale_factor;
    let norm_affine = compute_norm_affine(bbox, target_half_extent, custom.aspect_mode, rot_rad)?;

    let mut any_close = custom.closed;
    let normalized: Vec<(BezPath, bool, Option<[f32; 3]>)> = raw_paths
        .into_iter()
        .map(|(mut p, closed, col)| {
            if custom.closed
                && !closed
                && !p.elements().is_empty()
                && matches!(p.elements().first(), Some(PathEl::MoveTo(_)))
                && !matches!(p.elements().last(), Some(PathEl::ClosePath))
            {
                p.close_path();
            }
            any_close |= closed;
            let color = if custom.preserve_svg_colors { col } else { None };
            (norm_affine * &p, custom.closed || closed, color)
        })
        .collect();

    let mut set = sample_colored_bezpaths(
        &normalized,
        any_close,
        custom.show_contour,
        false,
        bars,
        max_contours,
    )?;

    let artwork_extent = (target_half_extent as f32 + 0.22).max(1.0);
    set.svg_artwork = rasterize_usvg_tree(&tree, norm_affine, artwork_extent);
    Ok(set)
}

fn rasterize_usvg_tree(
    tree: &usvg::Tree,
    norm_affine: kurbo::Affine,
    extent: f32,
) -> Option<RasterizedSvg> {
    let dim = SVG_RASTER_DIM;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(dim, dim)?;
    let to_px = kurbo::Affine::scale(dim as f64 / (2.0 * extent as f64))
        * kurbo::Affine::translate((extent as f64, extent as f64));
    let [a, b, c, d, e, f] = (to_px * norm_affine).as_coeffs();
    let ts = resvg::tiny_skia::Transform::from_row(
        a as f32, b as f32, c as f32, d as f32, e as f32, f as f32,
    );
    resvg::render(tree, ts, &mut pixmap.as_mut());

    // Convert premultiplied RGBA from tiny-skia into straight RGBA8 for `Rgba8UnormSrgb` upload.
    let mut rgba = pixmap.take();
    for px in rgba.as_chunks_mut::<4>().0 {
        let alpha = px[3];
        if alpha > 0 && alpha < 255 {
            let a_u32 = alpha as u32;
            let half = a_u32 / 2;
            px[0] = ((px[0] as u32 * 255 + half) / a_u32).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + half) / a_u32).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + half) / a_u32).min(255) as u8;
        }
    }

    Some(RasterizedSvg {
        width: dim,
        height: dim,
        rgba,
        extent,
    })
}

fn extract_usvg_color(path: &usvg::Path) -> Option<[f32; 3]> {
    let paint_color = path
        .stroke()
        .and_then(|s| match s.paint() {
            usvg::Paint::Color(c) => Some(*c),
            _ => None,
        })
        .or_else(|| {
            path.fill().and_then(|f| match f.paint() {
                usvg::Paint::Color(c) => Some(*c),
                _ => None,
            })
        })?;
    Some([
        paint_color.red as f32 / 255.0,
        paint_color.green as f32 / 255.0,
        paint_color.blue as f32 / 255.0,
    ])
}

fn collect_usvg_group(
    group: &usvg::Group,
    out: &mut Vec<(BezPath, bool, Option<[f32; 3]>)>,
    skip_unpainted: bool,
) {
    for node in group.children() {
        match node {
            usvg::Node::Group(sub) => collect_usvg_group(sub, out, skip_unpainted),
            usvg::Node::Path(path) => {
                if !path.is_visible() {
                    continue;
                }
                if skip_unpainted && path.fill().is_none() && path.stroke().is_none() {
                    continue;
                }

                let transformed = path.data().clone().transform(path.abs_transform());
                let data = transformed.as_ref().unwrap_or_else(|| path.data());
                let mut bez = BezPath::new();
                let mut closed = false;
                let mut has_open_subpath = false;

                for seg in data.segments() {
                    match seg {
                        PathSegment::MoveTo(p) => {
                            bez.move_to((p.x as f64, p.y as f64));
                            has_open_subpath = true;
                        }
                        PathSegment::LineTo(p) => {
                            if has_open_subpath {
                                bez.line_to((p.x as f64, p.y as f64));
                            } else {
                                bez.move_to((p.x as f64, p.y as f64));
                                has_open_subpath = true;
                            }
                        }
                        PathSegment::QuadTo(p1, p2) => {
                            if has_open_subpath {
                                bez.quad_to(
                                    (p1.x as f64, p1.y as f64),
                                    (p2.x as f64, p2.y as f64),
                                );
                            } else {
                                bez.move_to((p2.x as f64, p2.y as f64));
                                has_open_subpath = true;
                            }
                        }
                        PathSegment::CubicTo(p1, p2, p3) => {
                            if has_open_subpath {
                                bez.curve_to(
                                    (p1.x as f64, p1.y as f64),
                                    (p2.x as f64, p2.y as f64),
                                    (p3.x as f64, p3.y as f64),
                                );
                            } else {
                                bez.move_to((p3.x as f64, p3.y as f64));
                                has_open_subpath = true;
                            }
                        }
                        PathSegment::Close => {
                            if has_open_subpath {
                                bez.close_path();
                                has_open_subpath = false;
                                closed = true;
                            }
                        }
                    }
                }
                if bez.segments().next().is_some() {
                    out.push((bez, closed, extract_usvg_color(path)));
                }
            }
            usvg::Node::Image(_) | usvg::Node::Text(_) => {}
        }
    }
}

fn catmull_rom_bezpath(points: &[[f32; 2]], closed: bool) -> BezPath {
    let mut path = BezPath::new();
    let n = points.len();
    if n < 2 {
        return path;
    }

    let get_pt = |idx: isize| -> Point {
        if closed {
            let wrapped = idx.rem_euclid(n as isize) as usize;
            Point::new(points[wrapped][0] as f64, points[wrapped][1] as f64)
        } else {
            let clamped = idx.clamp(0, (n - 1) as isize) as usize;
            Point::new(points[clamped][0] as f64, points[clamped][1] as f64)
        }
    };

    path.move_to(get_pt(0));
    let seg_count = if closed { n } else { n - 1 };
    for i in 0..seg_count {
        let p0 = get_pt(i as isize - 1);
        let p1 = get_pt(i as isize);
        let p2 = get_pt(i as isize + 1);
        let p3 = get_pt(i as isize + 2);

        let c1 = Point::new(
            p1.x + (p2.x - p0.x) / 6.0,
            p1.y + (p2.y - p0.y) / 6.0,
        );
        let c2 = Point::new(
            p2.x - (p3.x - p1.x) / 6.0,
            p2.y - (p3.y - p1.y) / 6.0,
        );
        path.curve_to(c1, c2, p2);
    }
    if closed {
        path.close_path();
    }
    path
}

fn compute_norm_affine(
    bbox: Rect,
    target_half_extent: f64,
    aspect_mode: ShapeAspectMode,
    rot_rad: f64,
) -> Result<kurbo::Affine, String> {
    let w = bbox.width();
    let h = bbox.height();
    let max_dim = w.max(h);
    if max_dim <= 1e-6 {
        return Err("Shape bounding box is degenerate".to_string());
    }

    let cx = (bbox.x0 + bbox.x1) * 0.5;
    let cy = (bbox.y0 + bbox.y1) * 0.5;
    let (sx, sy) = match aspect_mode {
        ShapeAspectMode::Fit => {
            let s = (target_half_extent * 2.0) / max_dim;
            (s, s)
        }
        ShapeAspectMode::Stretch => {
            if h <= 1e-3 {
                let s = (target_half_extent * 2.0) / w.max(1e-5);
                (s, s)
            } else if w <= 1e-3 {
                let s = (target_half_extent * 2.0) / h.max(1e-5);
                (s, s)
            } else {
                (
                    (target_half_extent * 2.0) / w,
                    (target_half_extent * 2.0) / h,
                )
            }
        }
    };
    let center_scale =
        kurbo::Affine::scale_non_uniform(sx, sy) * kurbo::Affine::translate((-cx, -cy));
    Ok(if rot_rad.abs() > 1e-6 {
        kurbo::Affine::rotate(rot_rad) * center_scale
    } else {
        center_scale
    })
}

fn normalize_bezpath(
    path: &BezPath,
    target_half_extent: f64,
    aspect_mode: ShapeAspectMode,
) -> Result<BezPath, String> {
    let affine = compute_norm_affine(path.bounding_box(), target_half_extent, aspect_mode, 0.0)?;
    Ok(affine * path)
}

fn split_subpaths(
    path: &BezPath,
    force_single_close: bool,
    color: Option<[f32; 3]>,
) -> Vec<SubpathInfo> {
    let mut raw_paths: Vec<(BezPath, bool)> = Vec::new();
    let mut current = BezPath::new();
    let mut cur_closed = false;

    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if current.segments().next().is_some() {
                    raw_paths.push((current, cur_closed));
                    current = BezPath::new();
                    cur_closed = false;
                }
                current.move_to(p);
            }
            PathEl::LineTo(p) => current.line_to(p),
            PathEl::QuadTo(p1, p2) => current.quad_to(p1, p2),
            PathEl::CurveTo(p1, p2, p3) => current.curve_to(p1, p2, p3),
            PathEl::ClosePath => {
                cur_closed = true;
                current.close_path();
            }
        }
    }
    if current.segments().next().is_some() {
        raw_paths.push((current, cur_closed));
    }

    if raw_paths.len() == 1 && force_single_close && !raw_paths[0].1 {
        raw_paths[0].0.close_path();
        raw_paths[0].1 = true;
    }

    raw_paths
        .into_iter()
        .filter_map(|(sub, closed)| {
            let segments: Vec<PathSeg> = sub.segments().collect();
            if segments.is_empty() {
                return None;
            }
            let mut cumulative = Vec::with_capacity(segments.len() + 1);
            cumulative.push(0.0);
            let mut total = 0.0;
            for seg in &segments {
                total += seg.arclen(1e-4).max(0.0);
                cumulative.push(total);
            }
            if total <= 1e-5 {
                return None;
            }
            Some(SubpathInfo {
                segments,
                cumulative,
                arclen: total,
                closed,
                color,
            })
        })
        .collect()
}

fn allocate_counts(subpaths: &[SubpathInfo], total: usize, min_closed: usize) -> Vec<usize> {
    let n = subpaths.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![total];
    }

    let total_len: f64 = subpaths.iter().map(|s| s.arclen).sum();
    let effective_min = min_closed.min((total / n).max(1));
    let mut counts = vec![0usize; n];
    let mut sum = 0usize;

    for (i, sub) in subpaths.iter().enumerate() {
        let prop = ((sub.arclen / total_len) * total as f64).round() as usize;
        let c = prop.max(if sub.closed { effective_min } else { 2 });
        counts[i] = c;
        sum += c;
    }

    while sum > total {
        if let Some((idx, _)) = counts
            .iter()
            .enumerate()
            .filter(|(i, c)| **c > if subpaths[*i].closed { 3 } else { 2 })
            .max_by_key(|(_, c)| *c)
        {
            counts[idx] -= 1;
            sum -= 1;
        } else if let Some((idx, _)) = counts.iter().enumerate().max_by_key(|(_, c)| *c) {
            counts[idx] = counts[idx].saturating_sub(1);
            sum -= 1;
        } else {
            break;
        }
    }

    while sum < total {
        if let Some((idx, _)) = subpaths
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.arclen.total_cmp(&b.1.arclen))
        {
            counts[idx] += 1;
            sum += 1;
        } else {
            break;
        }
    }

    counts
}

fn sample_subpath_points(sub: &SubpathInfo, count: usize) -> Vec<(Point, (f64, f64))> {
    if count == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let target_s = if sub.closed {
            (i as f64 / count as f64) * sub.arclen
        } else if count == 1 {
            0.5 * sub.arclen
        } else {
            (i as f64 / (count - 1) as f64) * sub.arclen
        }
        .clamp(0.0, sub.arclen);
        out.push(eval_at_arclen(&sub.segments, &sub.cumulative, target_s));
    }
    out
}

fn sample_colored_bezpaths(
    paths: &[(BezPath, bool, Option<[f32; 3]>)],
    force_single_close: bool,
    show_contour: bool,
    is_linear_wave: bool,
    bar_count: usize,
    max_contours: usize,
) -> Result<ShapeSampleSet, String> {
    let mut subpaths = Vec::new();
    for (p, closed, col) in paths {
        subpaths.extend(split_subpaths(
            p,
            force_single_close && paths.len() == 1 && *closed,
            *col,
        ));
    }
    if subpaths.is_empty() {
        return Err("Shape contains no segments".to_string());
    }

    let any_closed = subpaths.iter().any(|s| s.closed);

    // 1. Sample `bar_count` FFT bar anchors with per-subpath outward normal orientation.
    let bar_counts = allocate_counts(&subpaths, bar_count, 4);
    let mut samples = Vec::with_capacity(bar_count);
    let mut sample_subpaths = Vec::with_capacity(subpaths.len());

    for (sub, &count) in subpaths.iter().zip(&bar_counts) {
        let start = samples.len();
        let pts = sample_subpath_points(sub, count);
        let raw_pts: Vec<Point> = pts.iter().map(|(p, _)| *p).collect();
        let area = if sub.closed {
            signed_polygon_area(&raw_pts)
        } else {
            1.0
        };
        let sign = if area >= 0.0 { 1.0 } else { -1.0 };

        for i in 0..pts.len() {
            if samples.len() >= bar_count {
                break;
            }
            let (p, tan) = pts[i];
            let mut tx = tan.0;
            let mut ty = tan.1;
            if (tx * tx + ty * ty).sqrt() <= 1e-6 && pts.len() >= 2 {
                let prev = raw_pts[(i + pts.len() - 1) % pts.len()];
                let next = raw_pts[(i + 1) % pts.len()];
                tx = next.x - prev.x;
                ty = next.y - prev.y;
            }
            let mag = (tx * tx + ty * ty).sqrt().max(1e-6);
            tx /= mag;
            ty /= mag;

            samples.push([
                p.x as f32,
                p.y as f32,
                (ty * sign) as f32,
                (-tx * sign) as f32,
            ]);
        }
        let added = samples.len() - start;
        if added > 0 {
            sample_subpaths.push((start, added, sub.closed));
        }
    }

    // 2. Sample up to `max_contours` crisp contour segments strictly within each subpath.
    let mut contours = Vec::new();
    if show_contour {
        let open_count: usize = subpaths.iter().filter(|s| !s.closed).count();
        let pt_budget = max_contours + open_count;
        let pt_counts = allocate_counts(&subpaths, pt_budget, 12);

        for (sub, &p_count) in subpaths.iter().zip(&pt_counts) {
            if p_count < 2 {
                continue;
            }
            let pts = sample_subpath_points(sub, p_count);
            let segs = if sub.closed { p_count } else { p_count - 1 };
            for i in 0..segs {
                if contours.len() >= max_contours {
                    break;
                }
                let a = pts[i].0;
                let b = pts[(i + 1) % p_count].0;
                contours.push(ContourSegment {
                    ax: a.x as f32,
                    ay: a.y as f32,
                    bx: b.x as f32,
                    by: b.y as f32,
                    color: sub.color,
                });
            }
        }
    }

    Ok(ShapeSampleSet {
        samples,
        sample_subpaths,
        contours,
        closed: any_closed,
        show_contour,
        is_linear_wave,
        svg_artwork: None,
    })
}

fn eval_at_arclen(segments: &[PathSeg], cumulative: &[f64], target_s: f64) -> (Point, (f64, f64)) {
    let mut seg_idx = 0usize;
    for i in 0..segments.len() {
        seg_idx = i;
        if target_s <= cumulative[i + 1] || i + 1 == segments.len() {
            break;
        }
    }

    let s0 = cumulative[seg_idx];
    let s1 = cumulative[seg_idx + 1];
    let seg_len = s1 - s0;
    let local_s = (target_s - s0).clamp(0.0, seg_len.max(0.0));
    let seg = segments[seg_idx];

    let t = if seg_len <= 1e-7 {
        0.5
    } else {
        solve_arclen_param(seg, local_s, seg_len)
    };

    let pt = eval_seg_point(seg, t);
    let d = eval_seg_deriv(seg, t);
    (pt, d)
}

fn solve_arclen_param(seg: PathSeg, target_local_s: f64, seg_len: f64) -> f64 {
    if target_local_s <= 0.0 {
        return 0.0;
    }
    if target_local_s >= seg_len {
        return 1.0;
    }

    let mut lo = 0.0f64;
    let mut hi = 1.0f64;
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        let len_mid = match seg {
            PathSeg::Line(l) => l.subsegment(0.0..mid).arclen(1e-4),
            PathSeg::Quad(q) => q.subsegment(0.0..mid).arclen(1e-4),
            PathSeg::Cubic(c) => c.subsegment(0.0..mid).arclen(1e-4),
        };
        if len_mid < target_local_s {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn eval_seg_point(seg: PathSeg, t: f64) -> Point {
    match seg {
        PathSeg::Line(l) => l.eval(t),
        PathSeg::Quad(q) => q.eval(t),
        PathSeg::Cubic(c) => c.eval(t),
    }
}

fn eval_seg_deriv(seg: PathSeg, t: f64) -> (f64, f64) {
    let v = match seg {
        PathSeg::Line(l) => l.deriv().eval(t).to_vec2(),
        PathSeg::Quad(q) => q.deriv().eval(t).to_vec2(),
        PathSeg::Cubic(c) => c.deriv().eval(t).to_vec2(),
    };
    (v.x, v.y)
}

fn signed_polygon_area(points: &[Point]) -> f64 {
    let mut sum = 0.0;
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    sum * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_shapes_produce_unit_normals() {
        for mode in [
            ShapeMode::RadialCircle,
            ShapeMode::LinearWave,
            ShapeMode::StarPolygon,
            ShapeMode::Heart,
            ShapeMode::Hexagon,
        ] {
            let set = ShapeSampleSet::from_style(mode, &CustomShapeDef::default(), 64, 0.42)
                .expect("built-in shape should sample cleanly");
            assert_eq!(set.samples.len(), 64);
            for s in set.samples {
                assert!(s[0].abs() <= 1.0 && s[1].abs() <= 1.0);
                let n_len = (s[2] * s[2] + s[3] * s[3]).sqrt();
                assert!((n_len - 1.0).abs() < 1e-3, "normal length was {n_len}");
            }
        }
    }

    #[test]
    fn usvg_full_document_and_svg_path_both_parse_and_normalize() {
        let svg_doc = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
            <rect x="0" y="0" width="200" height="100" fill="none" stroke="none"/>
            <g transform="translate(10,10)">
                <rect x="70" y="20" width="40" height="40" rx="8"/>
            </g>
        </svg>"#;

        let custom = CustomShapeDef {
            name: "Rounded Box".to_string(),
            svg_path_or_doc: svg_doc.to_string(),
            control_points: vec![],
            closed: true,
            show_contour: true,
            scale: 1.0,
            ..Default::default()
        };
        let set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &custom, 64, 0.42)
            .expect("full SVG document should parse with usvg");
        assert!(set.closed);
        assert!(set.samples.iter().any(|s| s[0].abs() >= 0.70 || s[1].abs() >= 0.70));
        assert!(set.samples.iter().all(|s| s[0].abs() <= 0.85 && s[1].abs() <= 0.85));

        let scaled = CustomShapeDef {
            scale: 1.5,
            ..custom.clone()
        };
        let scaled_set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &scaled, 96, 0.42)
            .expect("scaled SVG should parse");
        assert_eq!(scaled_set.samples.len(), 96);
        assert!(scaled_set.samples.iter().any(|s| s[0].abs() >= 1.10 || s[1].abs() >= 1.10));

        let path_only = CustomShapeDef::default();
        let wave_set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &path_only, 64, 0.42)
            .expect("SVG path string should parse with kurbo");
        assert!(!wave_set.closed);
    }

    #[test]
    fn multi_subpath_rotated_react_logo_preserves_rotations_without_jump_lines() {
        let react_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-11.5 -10.23174 23 20.46348">
            <circle cx="0" cy="0" r="2.05" fill="#61dafb"/>
            <g stroke="#61dafb" stroke-width="1" fill="none">
                <ellipse rx="11" ry="4.2"/>
                <ellipse rx="11" ry="4.2" transform="rotate(60)"/>
                <ellipse rx="11" ry="4.2" transform="rotate(120)"/>
            </g>
        </svg>"##;

        let custom = CustomShapeDef {
            name: "React Logo".to_string(),
            svg_path_or_doc: react_svg.to_string(),
            control_points: vec![],
            closed: false,
            show_contour: true,
            scale: 1.0,
            preserve_svg_colors: true,
            ..Default::default()
        };
        let set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &custom, 96, 0.42)
            .expect("React SVG should parse cleanly");
        assert_eq!(set.samples.len(), 96);

        // Preserve React cyan (#61dafb -> B ~ 0.98) on contour segments.
        let c0 = set.contours[0].color.expect("preserve_svg_colors must capture color");
        assert!(c0[2] > 0.90 && c0[0] < 0.45, "unexpected SVG color {c0:?}");

        // Rotated ellipses must reach near +/-0.70 vertically (unrotated ellipse only reaches ~0.30).
        let max_abs_y = set.samples.iter().map(|s| s[1].abs()).fold(0.0f32, f32::max);
        assert!(max_abs_y > 0.65, "expected rotated ellipses vertically, got max_abs_y={max_abs_y}");

        // Contour segments must stay local to each subpath without bridge jump lines.
        let max_seg_len = set
            .contours
            .iter()
            .map(|c| (c.bx - c.ax).hypot(c.by - c.ay))
            .fold(0.0f32, f32::max);
        assert!(max_seg_len < 0.25, "unexpected jump line segment len {max_seg_len}");
    }

    #[test]
    fn stretch_aspect_and_rotation_transform_sampled_anchors() {
        let wide_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 40">
            <rect x="0" y="0" width="200" height="40" stroke="white" fill="none"/>
        </svg>"##;
        let stretched = CustomShapeDef {
            svg_path_or_doc: wide_svg.to_string(),
            aspect_mode: ShapeAspectMode::Stretch,
            rotation_deg: 90.0,
            ..Default::default()
        };
        let set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &stretched, 48, 0.42).unwrap();
        assert_eq!(set.samples.len(), 48);
        let max_x = set.samples.iter().map(|s| s[0].abs()).fold(0.0f32, f32::max);
        let max_y = set.samples.iter().map(|s| s[1].abs()).fold(0.0f32, f32::max);
        assert!(max_x > 0.72 && max_y > 0.72, "stretch should fill both axes: {max_x}, {max_y}");
    }

    #[test]
    fn rasterizes_red_filled_and_stroked_123_svg_artwork() {
        let svg_doc = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" fill="red" class="bi bi-123" viewBox="0 0 16 16">
  <path d="M2.873 11.297V4.142H1.699L0 5.379v1.137l1.64-1.18h.06v5.961zm3.213-5.09v-.063c0-.618.44-1.169 1.196-1.169.676 0 1.174.44 1.174 1.106 0 .624-.42 1.101-.807 1.526L4.99 10.553v.744h4.78v-.99H6.643v-.069L8.41 8.252c.65-.724 1.237-1.332 1.237-2.27C9.646 4.849 8.723 4 7.308 4c-1.573 0-2.36 1.064-2.36 2.15v.057zm6.559 1.883h.786c.823 0 1.374.481 1.379 1.179.01.707-.55 1.216-1.421 1.21-.77-.005-1.326-.419-1.379-.953h-1.095c.042 1.053.938 1.918 2.464 1.918 1.478 0 2.642-.839 2.62-2.144-.02-1.143-.922-1.651-1.551-1.714v-.063c.535-.09 1.347-.66 1.326-1.678-.026-1.053-.933-1.855-2.359-1.845-1.5.005-2.317.88-2.348 1.898h1.116c.032-.498.498-.944 1.206-.944.703 0 1.206.435 1.206 1.07.005.64-.504 1.106-1.2 1.106h-.75z" stroke="red" stroke-width="0.5" stroke-linejoin="round"/>
</svg>"##;
        let custom = CustomShapeDef {
            name: "123 Badge".to_string(),
            svg_path_or_doc: svg_doc.to_string(),
            show_contour: false,
            show_svg_artwork: true,
            preserve_svg_colors: true,
            ..Default::default()
        };
        let set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &custom, 64, 0.42)
            .expect("123 SVG should parse and rasterize");
        assert!(set.contours.is_empty(), "contour segments should be omitted when show_contour=false");
        let art = set.svg_artwork.expect("full SVG artwork should rasterize even without contour");
        assert_eq!(art.width, 512);
        assert_eq!(art.height, 512);
        let red_pixels = art
            .rgba
            .chunks_exact(4)
            .filter(|px| px[0] > 200 && px[1] < 30 && px[2] < 30 && px[3] > 200)
            .count();
        assert!(red_pixels > 500, "expected vivid red SVG pixels, found {red_pixels}");
    }

    #[test]
    fn sample_subpaths_track_open_closed_and_multi_subpath_ranges() {
        let wave = ShapeSampleSet::from_style(
            ShapeMode::LinearWave,
            &CustomShapeDef::default(),
            48,
            0.42,
        )
        .unwrap();
        assert_eq!(wave.sample_subpaths, vec![(0, 48, false)]);

        let circle = ShapeSampleSet::from_style(
            ShapeMode::RadialCircle,
            &CustomShapeDef::default(),
            64,
            0.42,
        )
        .unwrap();
        assert_eq!(circle.sample_subpaths, vec![(0, 64, true)]);

        let react_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-11.5 -10.23174 23 20.46348">
            <circle cx="0" cy="0" r="2.05" fill="#61dafb"/>
            <g stroke="#61dafb" stroke-width="1" fill="none">
                <ellipse rx="11" ry="4.2"/>
                <ellipse rx="11" ry="4.2" transform="rotate(60)"/>
                <ellipse rx="11" ry="4.2" transform="rotate(120)"/>
            </g>
        </svg>"##;
        let custom = CustomShapeDef {
            svg_path_or_doc: react_svg.to_string(),
            ..Default::default()
        };
        let multi = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &custom, 96, 0.42).unwrap();
        assert!(multi.sample_subpaths.len() > 1);
        let total: usize = multi.sample_subpaths.iter().map(|(_, c, _)| *c).sum();
        assert_eq!(total, multi.samples.len());
        assert!(multi.sample_subpaths.iter().all(|(_, _, closed)| *closed));
    }

    #[test]
    fn builtin_svg_templates_sample_with_unit_normals_and_linear_wave_spans_wide() {
        for mode in [
            ShapeMode::RadialCircle,
            ShapeMode::LinearWave,
            ShapeMode::StarPolygon,
            ShapeMode::Heart,
            ShapeMode::Hexagon,
        ] {
            let tpl = CustomShapeDef::svg_template(mode);
            let set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &tpl, 64, 0.42)
                .unwrap_or_else(|e| panic!("template for {mode:?} failed to parse: {e}"));
            assert_eq!(set.samples.len(), 64, "expected 64 samples for {mode:?}");
            for s in &set.samples {
                let len = (s[2] * s[2] + s[3] * s[3]).sqrt();
                assert!((len - 1.0).abs() < 1e-2, "non-unit normal for {mode:?}: {s:?}");
            }
            if mode == ShapeMode::LinearWave {
                let min_x = set.samples.iter().map(|s| s[0]).fold(f32::INFINITY, f32::min);
                let max_x = set.samples.iter().map(|s| s[0]).fold(f32::NEG_INFINITY, f32::max);
                assert!((min_x + 0.88).abs() < 0.02, "min_x={min_x}");
                assert!((max_x - 0.88).abs() < 0.02, "max_x={max_x}");
                for s in &set.samples {
                    assert!(s[1].abs() < 0.02, "expected flat y=0, got {}", s[1]);
                    assert!((s[3] + 1.0).abs() < 0.02, "expected upward normal ny=-1, got {}", s[3]);
                }
            }
        }
    }

    #[test]
    fn malformed_or_closed_empty_svg_paths_never_panic() {
        let cases = [
            ("", true),
            ("Z", true),
            ("M 0 0", true),
            ("M 0 0 L 1 1 Z Z", true),
            ("L 10 10", true),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><path d=\"Z\"/></svg>", true),
        ];
        for (input, closed) in cases {
            let def = CustomShapeDef {
                svg_path_or_doc: input.to_string(),
                control_points: Vec::new(),
                closed,
                ..Default::default()
            };
            let _ = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &def, 32, 0.42);
        }
    }
}
