use serde::{Deserialize, Serialize};
use usvg::tiny_skia_path::PathSegment;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SvgComplexityTier {
    Safe,
    Moderate,
    Heavy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SvgComplexityReport {
    pub valid: bool,
    pub error: Option<String>,
    pub subpath_count: usize,
    pub segment_count: usize,
    pub filled_paths: usize,
    pub estimated_instances: usize,
    pub tier: SvgComplexityTier,
    pub warning: Option<String>,
    pub suggested_bar_count: u32,
    pub suggested_max_contours: u32,
}

fn inspect_usvg_group(
    group: &usvg::Group,
    subpath_count: &mut usize,
    segment_count: &mut usize,
    filled_paths: &mut usize,
) {
    for node in group.children() {
        match node {
            usvg::Node::Group(sub) => {
                inspect_usvg_group(sub, subpath_count, segment_count, filled_paths);
            }
            usvg::Node::Path(path) => {
                if !path.is_visible() {
                    continue;
                }
                if path.fill().is_none() && path.stroke().is_none() {
                    continue;
                }
                if path.fill().is_some() {
                    *filled_paths += 1;
                }
                for seg in path.data().segments() {
                    match seg {
                        PathSegment::MoveTo(_) => *subpath_count += 1,
                        PathSegment::LineTo(_)
                        | PathSegment::QuadTo(_, _)
                        | PathSegment::CubicTo(_, _, _) => *segment_count += 1,
                        PathSegment::Close => {}
                    }
                }
            }
            usvg::Node::Image(_) | usvg::Node::Text(_) => {}
        }
    }
}

fn inspect_svg_path_string(d: &str) -> (usize, usize) {
    let mut subpaths = 0usize;
    let mut segments = 0usize;
    for ch in d.chars() {
        match ch {
            'M' | 'm' => subpaths += 1,
            'L' | 'l' | 'H' | 'h' | 'V' | 'v' | 'C' | 'c' | 'S' | 's' | 'Q' | 'q' | 'T' | 't'
            | 'A' | 'a' => segments += 1,
            _ => {}
        }
    }
    (subpaths.max(1), segments)
}

pub fn analyze_svg_complexity(
    svg_path_or_doc: &str,
    bar_count: u32,
    max_contours: u32,
) -> SvgComplexityReport {
    let trimmed = svg_path_or_doc.trim();
    let clamped_bars = bar_count.clamp(16, 128);
    let clamped_contours = max_contours.clamp(32, 256);

    if trimmed.is_empty() {
        return SvgComplexityReport {
            valid: true,
            error: None,
            subpath_count: 1,
            segment_count: 4,
            filled_paths: 0,
            estimated_instances: clamped_bars as usize + 16,
            tier: SvgComplexityTier::Safe,
            warning: None,
            suggested_bar_count: clamped_bars,
            suggested_max_contours: clamped_contours,
        };
    }

    let mut subpath_count = 0usize;
    let mut segment_count = 0usize;
    let mut filled_paths = 0usize;

    if trimmed.starts_with('<') {
        match usvg::Tree::from_str(
            trimmed,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        ) {
            Ok(tree) => {
                inspect_usvg_group(
                    tree.root(),
                    &mut subpath_count,
                    &mut segment_count,
                    &mut filled_paths,
                );
                if segment_count == 0 {
                    return SvgComplexityReport {
                        valid: false,
                        error: Some("SVG document contains no drawable painted paths".to_string()),
                        subpath_count,
                        segment_count,
                        filled_paths,
                        estimated_instances: clamped_bars as usize,
                        tier: SvgComplexityTier::Safe,
                        warning: None,
                        suggested_bar_count: clamped_bars,
                        suggested_max_contours: clamped_contours,
                    };
                }
            }
            Err(err) => {
                return SvgComplexityReport {
                    valid: false,
                    error: Some(format!("Invalid SVG document: {err}")),
                    subpath_count: 0,
                    segment_count: 0,
                    filled_paths: 0,
                    estimated_instances: clamped_bars as usize,
                    tier: SvgComplexityTier::Safe,
                    warning: None,
                    suggested_bar_count: clamped_bars,
                    suggested_max_contours: clamped_contours,
                };
            }
        }
    } else {
        let (sp, seg) = inspect_svg_path_string(trimmed);
        subpath_count = sp;
        segment_count = seg;
    }

    let estimated_instances =
        clamped_bars as usize + (clamped_contours as usize).min(segment_count.max(8)) + 1;

    let (tier, warning, suggested_bar_count, suggested_max_contours) =
        if subpath_count > 24 || segment_count > 600 || estimated_instances > 320 {
            (
                SvgComplexityTier::Heavy,
                Some(format!(
                    "Heavy SVG geometry ({subpath_count} subpaths, {segment_count} segments, ~{estimated_instances} GPU instances) may raise iGPU usage above 10%. Consider reducing Bar Count or Contour Budget."
                )),
                clamped_bars.min(48),
                clamped_contours.min(96),
            )
        } else if subpath_count > 8 || segment_count > 200 || estimated_instances > 220 {
            (
                SvgComplexityTier::Moderate,
                Some(format!(
                    "Moderate SVG complexity ({subpath_count} subpaths, {segment_count} segments, ~{estimated_instances} GPU instances). Lowering Contour Budget can save iGPU bandwidth."
                )),
                clamped_bars.min(64),
                clamped_contours.min(128),
            )
        } else {
            (SvgComplexityTier::Safe, None, clamped_bars, clamped_contours)
        };

    SvgComplexityReport {
        valid: true,
        error: None,
        subpath_count,
        segment_count,
        filled_paths,
        estimated_instances,
        tier,
        warning,
        suggested_bar_count,
        suggested_max_contours,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_simple_svg_as_safe() {
        let svg = r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" stroke="#fff" fill="none"/></svg>"##;
        let report = analyze_svg_complexity(svg, 64, 128);
        assert!(report.valid);
        assert_eq!(report.tier, SvgComplexityTier::Safe);
        assert!(report.warning.is_none());
    }

    #[test]
    fn warns_on_heavy_svg_geometry() {
        let mut paths = String::new();
        for i in 0..30 {
            paths.push_str(&format!(
                r#"<path d="M {i} 0 L {i} 10 L {} 10 Z" stroke="white"/>"#,
                i + 1
            ));
        }
        let svg = format!(r#"<svg viewBox="0 0 64 64">{paths}</svg>"#);
        let report = analyze_svg_complexity(&svg, 96, 256);
        assert!(report.valid);
        assert_eq!(report.tier, SvgComplexityTier::Heavy);
        assert!(report.warning.is_some());
        assert_eq!(report.suggested_bar_count, 48);
        assert_eq!(report.suggested_max_contours, 96);
    }
}
