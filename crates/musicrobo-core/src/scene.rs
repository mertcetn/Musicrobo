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
            x: (self.center_x() / sw).clamp(0.02, 0.98),
            y: (self.center_y() / sh).clamp(0.02, 0.98),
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SnapGuides {
    pub vertical_center: bool,
    pub horizontal_center: bool,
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

/// Updates a widget's bounds from an Edit Mode drag/resize delta with center & 16px grid snapping.
pub fn apply_drag_and_snap(
    widget: &mut WidgetConfig,
    initial_rect: PixelRect,
    handle: DragHandle,
    delta_x: f32,
    delta_y: f32,
    screen_w: f32,
    screen_h: f32,
) -> SnapGuides {
    let mut guides = SnapGuides::default();
    const CENTER_SNAP_PX: f32 = 12.0;
    const GRID_PX: f32 = 16.0;
    const MIN_W: f32 = 110.0;
    const MIN_H: f32 = 44.0;

    let mut next = match handle {
        DragHandle::Move => {
            let mut left = (initial_rect.left + delta_x).clamp(0.0, screen_w - initial_rect.width());
            let mut top = (initial_rect.top + delta_y).clamp(0.0, screen_h - initial_rect.height());

            // Snap to 16px grid first, then override if near monitor center axes.
            left = (left / GRID_PX).round() * GRID_PX;
            top = (top / GRID_PX).round() * GRID_PX;

            let cx = left + initial_rect.width() * 0.5;
            let cy = top + initial_rect.height() * 0.5;
            if (cx - screen_w * 0.5).abs() <= CENTER_SNAP_PX {
                left = screen_w * 0.5 - initial_rect.width() * 0.5;
                guides.vertical_center = true;
            }
            if (cy - screen_h * 0.5).abs() <= CENTER_SNAP_PX {
                top = screen_h * 0.5 - initial_rect.height() * 0.5;
                guides.horizontal_center = true;
            }

            PixelRect {
                left,
                top,
                right: left + initial_rect.width(),
                bottom: top + initial_rect.height(),
            }
        }
        DragHandle::ResizeBottomRight => {
            let new_w = (initial_rect.width() + delta_x).clamp(MIN_W, screen_w * 0.92);
            let new_h = (initial_rect.height() + delta_y).clamp(MIN_H, screen_h * 0.92);
            let snapped_w = ((new_w / GRID_PX).round() * GRID_PX).max(MIN_W);
            let snapped_h = ((new_h / GRID_PX).round() * GRID_PX).max(MIN_H);
            PixelRect {
                left: initial_rect.left,
                top: initial_rect.top,
                right: initial_rect.left + snapped_w,
                bottom: initial_rect.top + snapped_h,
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
        );
        assert!(guides.vertical_center);
    }
}
