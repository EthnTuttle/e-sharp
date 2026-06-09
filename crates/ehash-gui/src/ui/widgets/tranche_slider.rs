use eframe::egui::{self, Color32, Rect, Response, Sense, Stroke, Ui, Vec2};

/// Minimum difficulty exponent (log2)
const MIN_DIFF: u64 = 10;
/// Maximum difficulty exponent (log2)
const MAX_DIFF: u64 = 50;

/// Thumb radius in pixels
const THUMB_RADIUS: f32 = 7.0;
/// Slider bar height in pixels
const BAR_HEIGHT: f32 = 20.0;
/// Total widget height (includes label space above)
const WIDGET_HEIGHT: f32 = 48.0;
/// Minimum pixel distance between thumbs (reserved for future constraint enforcement)
#[allow(dead_code)]
const MIN_THUMB_GAP_PX: f32 = 2.0;

/// A multi-thumb slider for configuring tranche difficulty boundaries.
///
/// Each threshold represents a log2 difficulty value between `MIN_DIFF` and `MAX_DIFF`.
/// Colored segments are drawn between consecutive thresholds using the provided colors.
/// Returns a `Response` indicating if any thumb was dragged.
pub fn tranche_slider(
    ui: &mut Ui,
    thresholds: &mut [u64],
    colors: &[Color32],
) -> Response {
    let desired_size = Vec2::new(ui.available_width().max(200.0), WIDGET_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click_and_drag());

    let bar_rect = Rect::from_min_max(
        egui::pos2(rect.left() + THUMB_RADIUS, rect.bottom() - BAR_HEIGHT),
        egui::pos2(rect.right() - THUMB_RADIUS, rect.bottom()),
    );

    let painter = ui.painter_at(rect);

    // Background bar
    painter.rect_filled(bar_rect, 3.0, Color32::from_gray(40));

    let range = (MAX_DIFF - MIN_DIFF) as f32;

    // Helper: map a difficulty value to an x pixel position
    let val_to_x = |val: u64| -> f32 {
        let t = (val.clamp(MIN_DIFF, MAX_DIFF) - MIN_DIFF) as f32 / range;
        bar_rect.left() + t * bar_rect.width()
    };

    // Helper: map an x pixel position back to a difficulty value
    let x_to_val = |x: f32| -> u64 {
        let t = ((x - bar_rect.left()) / bar_rect.width()).clamp(0.0, 1.0);
        (MIN_DIFF as f32 + t * range).round() as u64
    };

    // Draw colored segments between thresholds
    // Segments: [MIN_DIFF..thresholds[0]], [thresholds[0]..thresholds[1]], ...
    // We have N thresholds creating N+1 segments, but we only color between boundaries.
    // For N thresholds we have N-1 interior segments (between consecutive thumbs)
    // plus the left edge and right edge segments.
    {
        let mut segments: Vec<(f32, f32)> = Vec::new();
        let mut x_prev = bar_rect.left();
        for &thresh in thresholds.iter() {
            let x = val_to_x(thresh);
            segments.push((x_prev, x));
            x_prev = x;
        }
        segments.push((x_prev, bar_rect.right()));

        for (i, &(x_start, x_end)) in segments.iter().enumerate() {
            let color = colors
                .get(i)
                .copied()
                .unwrap_or(Color32::from_gray(80));
            if x_end > x_start + 0.5 {
                let seg_rect = Rect::from_min_max(
                    egui::pos2(x_start, bar_rect.top()),
                    egui::pos2(x_end, bar_rect.bottom()),
                );
                painter.rect_filled(seg_rect, 2.0, color);
            }
        }
    }

    // Handle dragging
    if response.dragged() || response.drag_started() {
        if let Some(pointer_pos) = response.interact_pointer_pos() {
            // Find nearest thumb
            let mut nearest_idx: Option<usize> = None;
            let mut nearest_dist = f32::MAX;

            for (i, &thresh) in thresholds.iter().enumerate() {
                let thumb_x = val_to_x(thresh);
                let dist = (pointer_pos.x - thumb_x).abs();
                if dist < nearest_dist {
                    nearest_dist = dist;
                    nearest_idx = Some(i);
                }
            }

            // Only drag if reasonably close (within 30px or if actively dragging)
            if let Some(idx) = nearest_idx {
                if nearest_dist < 30.0 || response.dragged() {
                    let new_val = x_to_val(pointer_pos.x);

                    // Clamp between neighbors to prevent crossing
                    let min_val = if idx == 0 {
                        MIN_DIFF
                    } else {
                        thresholds[idx - 1] + 1
                    };
                    let max_val = if idx == thresholds.len() - 1 {
                        MAX_DIFF
                    } else {
                        thresholds[idx + 1] - 1
                    };

                    thresholds[idx] = new_val.clamp(min_val, max_val);
                }
            }
        }
    }

    // Draw thumbs and labels
    for (i, &thresh) in thresholds.iter().enumerate() {
        let x = val_to_x(thresh);
        let thumb_center = egui::pos2(x, bar_rect.center().y);

        // Thumb circle
        let is_hovered = response.hovered()
            && ui
                .input(|inp| inp.pointer.hover_pos())
                .map(|p| (p.x - x).abs() < THUMB_RADIUS * 2.0)
                .unwrap_or(false);

        let thumb_color = if is_hovered {
            Color32::WHITE
        } else {
            Color32::from_gray(220)
        };

        painter.circle(
            thumb_center,
            THUMB_RADIUS,
            thumb_color,
            Stroke::new(1.5, Color32::from_gray(60)),
        );

        // Label above thumb
        let label_pos = egui::pos2(x, bar_rect.top() - 14.0);
        let label = format!("2^{}", thresh);
        painter.text(
            label_pos,
            egui::Align2::CENTER_BOTTOM,
            label,
            egui::FontId::proportional(11.0),
            Color32::from_gray(200),
        );

        // Show index below if there is room
        let _ = i; // index available for future use
    }

    response
}

/// The range of valid difficulty exponents.
pub const DIFFICULTY_RANGE: std::ops::RangeInclusive<u64> = MIN_DIFF..=MAX_DIFF;
