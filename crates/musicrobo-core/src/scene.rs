use crate::profile::{NormalizedRect, WidgetConfig, WidgetProfile};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl PixelRect {
    pub fn from_normalized(norm: NormalizedRect, screen_w: f32, screen_h: f32) -> Self {
        let w = (norm.width * screen_w).max(48.0);
        let h = (norm.height * screen_h).max(32.0);
        let cx = norm.x * screen_w;
        let cy = norm.y * screen_h;
        Self {
            left: cx - w * 0.5,
            top: cy - h * 0.5,
            right: cx + w * 0.5,
            bottom: cy + h * 0.5,
        }
    }

    pub fn to_normalized(self, screen_w: f32, screen_h: f32) -> NormalizedRect {
        let sw = screen_w.max(1.0);
        let sh = screen_h.max(1.0);
        NormalizedRect {
            x: (self.center_x() / sw).clamp(0.0, 1.0),
            y: (self.center_y() / sh).clamp(0.0, 1.0),
            width: (self.width() / sw).clamp(0.05, 0.95),
            height: (self.height() / sh).clamp(0.03, 0.95),
        }
    }

    pub fn width(self) -> f32 {
        (self.right - self.left).max(1.0)
    }

    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(1.0)
    }

    pub fn center_x(self) -> f32 {
        (self.left + self.right) * 0.5
    }

    pub fn center_y(self) -> f32 {
        (self.top + self.bottom) * 0.5
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.left && px <= self.right && py >= self.top && py <= self.bottom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragHandle {
    Move,
    ResizeBottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditHit {
    pub widget_index: usize,
    pub handle: DragHandle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SnapGuides {
    pub vertical_center: bool,
    pub horizontal_center: bool,
    pub vertical_line_x: Option<f32>,
    pub horizontal_line_y: Option<f32>,
}

/// Hit-tests visible widgets in descending `z_index` order.
pub fn hit_test_widgets(
    profile: &WidgetProfile,
    px: f32,
    py: f32,
    screen_w: f32,
    screen_h: f32,
) -> Option<EditHit> {
    let mut indices: Vec<usize> = (0..profile.widgets.len())
        .filter(|&i| profile.widgets[i].visible)
        .collect();
    indices.sort_by(|&a, &b| profile.widgets[b].z_index.cmp(&profile.widgets[a].z_index));

    const HANDLE_SIZE: f32 = 22.0;

    for idx in indices {
        let rect = PixelRect::from_normalized(profile.widgets[idx].bounds, screen_w, screen_h);
        let handle_rect = PixelRect {
            left: rect.right - HANDLE_SIZE,
            top: rect.bottom - HANDLE_SIZE,
            right: rect.right + 6.0,
            bottom: rect.bottom + 6.0,
        };
        if handle_rect.contains(px, py) {
            return Some(EditHit {
                widget_index: idx,
                handle: DragHandle::ResizeBottomRight,
            });
        }
        if rect.contains(px, py) {
            return Some(EditHit {
                widget_index: idx,
                handle: DragHandle::Move,
            });
        }
    }

    None
}

fn pick_best_axis_snap(
    candidates: &[(f32, f32, f32, bool)],
    raw_val: f32,
    snap_px: f32,
    grid_px: f32,
    min_val: f32,
    max_val: f32,
) -> (f32, Option<f32>, bool) {
    let mut best: Option<(f32, f32, f32, bool)> = None;
    for &(dist, snapped_val, guide_pos, is_center) in candidates {
        if dist <= snap_px
            && snapped_val >= min_val - 0.5
            && snapped_val <= max_val + 0.5
            && best.as_ref().is_none_or(|b| dist < b.0)
        {
            best = Some((dist, snapped_val.clamp(min_val, max_val), guide_pos, is_center));
        }
    }
    if let Some((_, val, guide, is_center)) = best {
        (val, Some(guide), is_center)
    } else {
        let grid_snapped = ((raw_val / grid_px).round() * grid_px).clamp(min_val, max_val);
        (grid_snapped, None, false)
    }
}

/// Updates a widget's bounds from an Edit Mode drag/resize delta using a shared 16 px grid,
/// monitor center axes, and peer-widget edge/center/dimension alignment.
#[allow(clippy::too_many_arguments)]
pub fn apply_drag_and_snap(
    widget: &mut WidgetConfig,
    initial_rect: PixelRect,
    handle: DragHandle,
    delta_x: f32,
    delta_y: f32,
    screen_w: f32,
    screen_h: f32,
    peers: &[PixelRect],
) -> SnapGuides {
    let mut guides = SnapGuides::default();
    const SNAP_PX: f32 = 10.0;
    const GRID_PX: f32 = 16.0;
    const MIN_W: f32 = 112.0;
    const MIN_H: f32 = 48.0;

    let mut next = match handle {
        DragHandle::Move => {
            let w = initial_rect.width();
            let h = initial_rect.height();
            let max_left = (screen_w - w).max(0.0);
            let max_top = (screen_h - h).max(0.0);
            let raw_left = (initial_rect.left + delta_x).clamp(0.0, max_left);
            let raw_top = (initial_rect.top + delta_y).clamp(0.0, max_top);

            let mut x_cands = Vec::with_capacity(1 + peers.len() * 5);
            let screen_cx = screen_w * 0.5;
            x_cands.push((
                ((raw_left + w * 0.5) - screen_cx).abs(),
                screen_cx - w * 0.5,
                screen_cx,
                true,
            ));
            for p in peers {
                x_cands.push(((raw_left - p.left).abs(), p.left, p.left, false));
                x_cands.push((((raw_left + w) - p.right).abs(), p.right - w, p.right, false));
                x_cands.push((
                    ((raw_left + w * 0.5) - p.center_x()).abs(),
                    p.center_x() - w * 0.5,
                    p.center_x(),
                    false,
                ));
                x_cands.push(((raw_left - p.right).abs(), p.right, p.right, false));
                x_cands.push((((raw_left + w) - p.left).abs(), p.left - w, p.left, false));
            }
            let (left, gx, v_center) =
                pick_best_axis_snap(&x_cands, raw_left, SNAP_PX, GRID_PX, 0.0, max_left);
            guides.vertical_line_x = gx;
            guides.vertical_center = v_center;

            let mut y_cands = Vec::with_capacity(1 + peers.len() * 5);
            let screen_cy = screen_h * 0.5;
            y_cands.push((
                ((raw_top + h * 0.5) - screen_cy).abs(),
                screen_cy - h * 0.5,
                screen_cy,
                true,
            ));
            for p in peers {
                y_cands.push(((raw_top - p.top).abs(), p.top, p.top, false));
                y_cands.push((((raw_top + h) - p.bottom).abs(), p.bottom - h, p.bottom, false));
                y_cands.push((
                    ((raw_top + h * 0.5) - p.center_y()).abs(),
                    p.center_y() - h * 0.5,
                    p.center_y(),
                    false,
                ));
                y_cands.push(((raw_top - p.bottom).abs(), p.bottom, p.bottom, false));
                y_cands.push((((raw_top + h) - p.top).abs(), p.top - h, p.top, false));
            }
            let (top, gy, h_center) =
                pick_best_axis_snap(&y_cands, raw_top, SNAP_PX, GRID_PX, 0.0, max_top);
            guides.horizontal_line_y = gy;
            guides.horizontal_center = h_center;

            PixelRect {
                left,
                top,
                right: left + w,
                bottom: top + h,
            }
        }
        DragHandle::ResizeBottomRight => {
            let min_right = (initial_rect.left + MIN_W).min(screen_w);
            let max_right = (initial_rect.left + screen_w * 0.92).min(screen_w);
            let raw_right = (initial_rect.left + initial_rect.width() + delta_x)
                .clamp(min_right, max_right);

            let min_bottom = (initial_rect.top + MIN_H).min(screen_h);
            let max_bottom = (initial_rect.top + screen_h * 0.92).min(screen_h);
            let raw_bottom = (initial_rect.top + initial_rect.height() + delta_y)
                .clamp(min_bottom, max_bottom);

            let mut r_cands = Vec::with_capacity(1 + peers.len() * 4);
            let screen_cx = screen_w * 0.5;
            r_cands.push(((raw_right - screen_cx).abs(), screen_cx, screen_cx, true));
            for p in peers {
                r_cands.push(((raw_right - p.right).abs(), p.right, p.right, false));
                r_cands.push(((raw_right - p.left).abs(), p.left, p.left, false));
                r_cands.push(((raw_right - p.center_x()).abs(), p.center_x(), p.center_x(), false));
                let match_w_right = initial_rect.left + p.width();
                r_cands.push((
                    (raw_right - match_w_right).abs(),
                    match_w_right,
                    match_w_right,
                    false,
                ));
            }
            let (right, gx, v_center) =
                pick_best_axis_snap(&r_cands, raw_right, SNAP_PX, GRID_PX, min_right, max_right);
            guides.vertical_line_x = gx;
            guides.vertical_center = v_center;

            let mut b_cands = Vec::with_capacity(1 + peers.len() * 4);
            let screen_cy = screen_h * 0.5;
            b_cands.push(((raw_bottom - screen_cy).abs(), screen_cy, screen_cy, true));
            for p in peers {
                b_cands.push(((raw_bottom - p.bottom).abs(), p.bottom, p.bottom, false));
                b_cands.push(((raw_bottom - p.top).abs(), p.top, p.top, false));
                b_cands.push(((raw_bottom - p.center_y()).abs(), p.center_y(), p.center_y(), false));
                let match_h_bottom = initial_rect.top + p.height();
                b_cands.push((
                    (raw_bottom - match_h_bottom).abs(),
                    match_h_bottom,
                    match_h_bottom,
                    false,
                ));
            }
            let (bottom, gy, h_center) =
                pick_best_axis_snap(&b_cands, raw_bottom, SNAP_PX, GRID_PX, min_bottom, max_bottom);
            guides.horizontal_line_y = gy;
            guides.horizontal_center = h_center;

            PixelRect {
                left: initial_rect.left,
                top: initial_rect.top,
                right,
                bottom,
            }
        }
    };

    // Keep bounds inside screen.
    if next.right > screen_w {
        let shift = next.right - screen_w;
        next.left = (next.left - shift).max(0.0);
        next.right = screen_w;
    }
    if next.bottom > screen_h {
        let shift = next.bottom - screen_h;
        next.top = (next.top - shift).max(0.0);
        next.bottom = screen_h;
    }

    widget.bounds = next.to_normalized(screen_w, screen_h);
    guides
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_tests_resize_handle_and_snaps_to_center() {
        let mut profile = WidgetProfile::default_cosmic_clarity();
        let vis_rect = PixelRect::from_normalized(profile.widgets[0].bounds, 1920.0, 1080.0);

        let hit_move = hit_test_widgets(&profile, vis_rect.center_x(), vis_rect.center_y(), 1920.0, 1080.0)
            .expect("should hit center");
        assert_eq!(hit_move.widget_index, 0);
        assert_eq!(hit_move.handle, DragHandle::Move);

        let hit_resize = hit_test_widgets(&profile, vis_rect.right - 4.0, vis_rect.bottom - 4.0, 1920.0, 1080.0)
            .expect("should hit resize corner");
        assert_eq!(hit_resize.handle, DragHandle::ResizeBottomRight);

        // Move slightly off-center and confirm snapping triggers vertical_center guide.
        let shifted = PixelRect {
            left: 960.0 - vis_rect.width() * 0.5 - 6.0,
            top: vis_rect.top,
            right: 960.0 + vis_rect.width() * 0.5 - 6.0,
            bottom: vis_rect.bottom,
        };
        let guides = apply_drag_and_snap(
            &mut profile.widgets[0],
            shifted,
            DragHandle::Move,
            1.0,
            0.0,
            1920.0,
            1080.0,
            &[],
        );
        assert!(guides.vertical_center);
        assert_eq!(guides.vertical_line_x, Some(960.0));
    }

    #[test]
    fn peer_snapping_aligns_equal_sized_widgets_with_zero_offset() {
        let mut profile = WidgetProfile::default_cosmic_clarity();
        let peer = PixelRect {
            left: 320.0,
            top: 240.0,
            right: 640.0,
            bottom: 432.0,
        };
        let mut moved = profile.widgets[1].clone();
        moved.bounds = peer.to_normalized(1920.0, 1080.0);

        let shifted_start = PixelRect {
            left: peer.left - 6.0,
            top: peer.top + 5.0,
            right: peer.right - 6.0,
            bottom: peer.bottom + 5.0,
        };
        let guides = apply_drag_and_snap(
            &mut moved,
            shifted_start,
            DragHandle::Move,
            0.0,
            0.0,
            1920.0,
            1080.0,
            &[peer],
        );
        let final_rect = PixelRect::from_normalized(moved.bounds, 1920.0, 1080.0);
        assert!((final_rect.left - peer.left).abs() < 0.1);
        assert!((final_rect.top - peer.top).abs() < 0.1);
        assert!((final_rect.right - peer.right).abs() < 0.1);
        assert!((final_rect.bottom - peer.bottom).abs() < 0.1);
        assert_eq!(guides.vertical_line_x, Some(peer.left));
        assert_eq!(guides.horizontal_line_y, Some(peer.top));

        // Resize another widget close to `peer` width/height and verify exact match snap.
        let mut resized = profile.widgets[2].clone();
        let start_resize = PixelRect {
            left: 800.0,
            top: 300.0,
            right: 800.0 + peer.width() - 5.0,
            bottom: 300.0 + peer.height() + 4.0,
        };
        apply_drag_and_snap(
            &mut resized,
            start_resize,
            DragHandle::ResizeBottomRight,
            0.0,
            0.0,
            1920.0,
            1080.0,
            &[peer],
        );
        let resized_rect = PixelRect::from_normalized(resized.bounds, 1920.0, 1080.0);
        assert!((resized_rect.width() - peer.width()).abs() < 0.25);
        assert!((resized_rect.height() - peer.height()).abs() < 0.25);
        let _ = &mut profile;
    }
}
