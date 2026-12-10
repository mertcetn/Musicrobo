use kurbo::{BezPath, ParamCurve, ParamCurveArclen, ParamCurveDeriv, PathSeg, Point, Shape};
use musicrobo_core::{CustomShapeDef, ShapeMode};
use std::f64::consts::{PI, TAU};
use usvg::tiny_skia_path::PathSegment;

pub const SHAPE_SAMPLE_COUNT: usize = 64;

/// 64 equidistant samples along a normalized visualizer shape path.
/// Each sample packs `[pos_x, pos_y, normal_x, normal_y]` in widget-local space `[-1.0, 1.0]`.
#[derive(Debug, Clone)]
pub struct ShapeSampleSet {
    pub samples: [[f32; 4]; SHAPE_SAMPLE_COUNT],
    pub closed: bool,
    pub show_contour: bool,
    pub is_linear_wave: bool,
}

impl ShapeSampleSet {
    pub fn from_style(mode: ShapeMode, custom: &CustomShapeDef) -> Result<Self, String> {
        if mode == ShapeMode::LinearWave {
            return Ok(Self::linear_wave());
        }

        let (path, closed, show_contour) = match mode {
            ShapeMode::RadialCircle => (circle_bezpath(0.55), true, true),
            ShapeMode::LinearWave => unreachable!(),
            ShapeMode::StarPolygon => (star_bezpath(5, 0.72, 0.34), true, true),
            ShapeMode::Heart => (heart_bezpath()?, true, true),
            ShapeMode::Hexagon => (regular_polygon_bezpath(6, 0.68), true, true),
            ShapeMode::CustomSvg => {
                let (p, inferred_closed) = parse_custom_bezpath(custom)?;
                (p, custom.closed || inferred_closed, custom.show_contour)
            }
        };

        let samples = sample_bezpath_equidistant(&path, closed)?;
        Ok(Self {
            samples,
            closed,
            show_contour,
            is_linear_wave: false,
        })
    }

    fn linear_wave() -> Self {
        let mut samples = [[0.0f32; 4]; SHAPE_SAMPLE_COUNT];
        for (i, slot) in samples.iter_mut().enumerate() {
            let t = i as f32 / (SHAPE_SAMPLE_COUNT - 1) as f32;
            let x = -0.88 + t * 1.76;
            *slot = [x, 0.0, 0.0, -1.0];
        }
        Self {
            samples,
            closed: false,
            show_contour: true,
            is_linear_wave: true,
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
    // Classic smooth SVG heart in a 0..100 box, normalized later into [-0.68, 0.68].
    let d = "M 50 86 C 22 66 8 46 8 29 C 8 15 19 6 32 6 C 41 6 47 11 50 18 C 53 11 59 6 68 6 C 81 6 92 15 92 29 C 92 46 78 66 50 86 Z";
    let raw = BezPath::from_svg(d).map_err(|e| format!("Invalid builtin heart path: {e}"))?;
    normalize_bezpath(&raw, 0.66)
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
            let norm = normalize_bezpath(&path, target_extent)?;
            return Ok((norm, custom.closed));
        }
        return Err("Custom shape has neither SVG path data nor control points".to_string());
    }

    let (raw, has_close) = if trimmed.starts_with('<') {
        extract_bezpath_from_svg_doc(trimmed)?
    } else {
        let p = BezPath::from_svg(trimmed)
            .map_err(|e| format!("Invalid SVG path data: {e}"))?;
        let closed = p.elements().iter().any(|el| matches!(el, kurbo::PathEl::ClosePath));
        (p, closed)
    };

    let mut path = raw;
    if custom.closed && !has_close {
        path.close_path();
    }
    let norm = normalize_bezpath(&path, target_extent)?;
    Ok((norm, custom.closed || has_close))
}

fn extract_bezpath_from_svg_doc(svg_doc: &str) -> Result<(BezPath, bool), String> {
    let tree = usvg::Tree::from_str(
        svg_doc,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .map_err(|e| format!("Failed to parse SVG document: {e}"))?;

    let mut combined = BezPath::new();
    let mut has_close = false;
    collect_usvg_group(tree.root(), &mut combined, &mut has_close, true);

    if combined.segments().next().is_none() {
        // Fallback: include unpainted paths if the SVG had explicit fill="none" stroke="none".
        collect_usvg_group(tree.root(), &mut combined, &mut has_close, false);
    }

    if combined.segments().next().is_none() {
        return Err("SVG document contains no drawable vector path".to_string());
    }
    Ok((combined, has_close))
}

fn collect_usvg_group(
    group: &usvg::Group,
    out: &mut BezPath,
    has_close: &mut bool,
    skip_unpainted: bool,
) {
    for node in group.children() {
        match node {
            usvg::Node::Group(sub) => collect_usvg_group(sub, out, has_close, skip_unpainted),
            usvg::Node::Path(path) => {
                if !path.is_visible() {
                    continue;
                }
                if skip_unpainted && path.fill().is_none() && path.stroke().is_none() {
                    continue;
                }
                for seg in path.data().segments() {
                    match seg {
                        PathSegment::MoveTo(p) => out.move_to((p.x as f64, p.y as f64)),
                        PathSegment::LineTo(p) => out.line_to((p.x as f64, p.y as f64)),
                        PathSegment::QuadTo(p1, p2) => {
                            out.quad_to((p1.x as f64, p1.y as f64), (p2.x as f64, p2.y as f64));
                        }
                        PathSegment::CubicTo(p1, p2, p3) => {
                            out.curve_to(
                                (p1.x as f64, p1.y as f64),
                                (p2.x as f64, p2.y as f64),
                                (p3.x as f64, p3.y as f64),
                            );
                        }
                        PathSegment::Close => {
                            out.close_path();
                            *has_close = true;
                        }
                    }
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

fn normalize_bezpath(path: &BezPath, target_half_extent: f64) -> Result<BezPath, String> {
    let bbox = path.bounding_box();
    let w = bbox.width();
    let h = bbox.height();
    let max_dim = w.max(h);
    if max_dim <= 1e-6 {
        return Err("Shape bounding box is degenerate".to_string());
    }

    let cx = (bbox.x0 + bbox.x1) * 0.5;
    let cy = (bbox.y0 + bbox.y1) * 0.5;
    let scale = (target_half_extent * 2.0) / max_dim;
    let transform = kurbo::Affine::translate((-cx * scale, -cy * scale))
        * kurbo::Affine::scale(scale);
    Ok(transform * path)
}

fn sample_bezpath_equidistant(
    path: &BezPath,
    closed: bool,
) -> Result<[[f32; 4]; SHAPE_SAMPLE_COUNT], String> {
    let segments: Vec<PathSeg> = path.segments().collect();
    if segments.is_empty() {
        return Err("Shape contains no segments".to_string());
    }

    let mut cumulative = Vec::with_capacity(segments.len() + 1);
    cumulative.push(0.0f64);
    let mut total_len = 0.0f64;
    for seg in &segments {
        let len = seg.arclen(1e-4).max(0.0);
        total_len += len;
        cumulative.push(total_len);
    }

    if total_len <= 1e-5 {
        return Err("Shape perimeter length is zero".to_string());
    }

    let mut raw_points = Vec::with_capacity(SHAPE_SAMPLE_COUNT);
    let mut raw_tangents = Vec::with_capacity(SHAPE_SAMPLE_COUNT);

    for i in 0..SHAPE_SAMPLE_COUNT {
        let target_s = if closed {
            (i as f64 / SHAPE_SAMPLE_COUNT as f64) * total_len
        } else {
            (i as f64 / (SHAPE_SAMPLE_COUNT - 1) as f64) * total_len
        }
        .clamp(0.0, total_len);

        let (pt, tan) = eval_at_arclen(&segments, &cumulative, target_s);
        raw_points.push(pt);
        raw_tangents.push(tan);
    }

    // Determine winding orientation in screen space (+Y down) so closed paths always push outward.
    let area = if closed {
        signed_polygon_area(&raw_points)
    } else {
        1.0
    };
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };

    let mut out = [[0.0f32; 4]; SHAPE_SAMPLE_COUNT];
    for i in 0..SHAPE_SAMPLE_COUNT {
        let p = raw_points[i];
        let mut tx = raw_tangents[i].0;
        let mut ty = raw_tangents[i].1;
        let mag = (tx * tx + ty * ty).sqrt();
        if mag <= 1e-6 {
            // Finite difference fallback across neighboring samples.
            let prev = raw_points[(i + SHAPE_SAMPLE_COUNT - 1) % SHAPE_SAMPLE_COUNT];
            let next = raw_points[(i + 1) % SHAPE_SAMPLE_COUNT];
            tx = next.x - prev.x;
            ty = next.y - prev.y;
        }
        let mag = (tx * tx + ty * ty).sqrt().max(1e-6);
        tx /= mag;
        ty /= mag;

        // Right-hand normal (ty, -tx) points outward for CW loops in +Y-down coords,
        // and UP (0, -1) for left-to-right open waves.
        let nx = (ty * sign) as f32;
        let ny = (-tx * sign) as f32;

        out[i] = [p.x as f32, p.y as f32, nx, ny];
    }

    Ok(out)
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

    // Bisect on the subsegment [0..t] arc length for deterministic precision.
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
            let set = ShapeSampleSet::from_style(mode, &CustomShapeDef::default())
                .expect("built-in shape should sample cleanly");
            assert_eq!(set.samples.len(), SHAPE_SAMPLE_COUNT);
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
        };
        let set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &custom)
            .expect("full SVG document should parse with usvg");
        assert!(set.closed);
        assert!(set.samples.iter().any(|s| s[0].abs() >= 0.70 || s[1].abs() >= 0.70));
        assert!(set.samples.iter().all(|s| s[0].abs() <= 0.85 && s[1].abs() <= 0.85));

        let scaled = CustomShapeDef { scale: 1.5, ..custom };
        let scaled_set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &scaled)
            .expect("scaled SVG should parse");
        assert!(scaled_set.samples.iter().any(|s| s[0].abs() >= 1.10 || s[1].abs() >= 1.10));

        let path_only = CustomShapeDef::default();
        let wave_set = ShapeSampleSet::from_style(ShapeMode::CustomSvg, &path_only)
            .expect("SVG path string should parse with kurbo");
        assert!(!wave_set.closed);
    }
}
