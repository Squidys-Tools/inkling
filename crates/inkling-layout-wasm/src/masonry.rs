use serde::{Deserialize, Serialize};

const MAX_STACK_LANES: usize = 16;

/// Computed placement for one card in the virtualized masonry grid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CardPlacement {
    pub index: u32,
    pub lane: u16,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MasonryLayout {
    pub lanes: u16,
    pub lane_width: f32,
    pub total_height: f32,
    pub placements: Vec<CardPlacement>,
}

/// Computes optimal column count for `container_width` given minimum column width and gap.
/// Always returns at least `1` and guards against degenerate zero/negative/non-finite dimensions.
#[must_use]
pub fn compute_lane_count(container_width: f32, min_lane_width: f32, gap: f32) -> u16 {
    if !container_width.is_finite()
        || !min_lane_width.is_finite()
        || container_width <= 0.0
        || min_lane_width <= 0.0
    {
        return 1;
    }
    let safe_gap = if gap.is_finite() { gap.max(0.0) } else { 0.0 };
    let denom = min_lane_width + safe_gap;
    if denom <= 0.0 {
        return 1;
    }
    let raw = ((container_width + safe_gap) / denom).floor();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = (raw as u32).clamp(1, 16);
    u16::try_from(count).unwrap_or(1)
}

/// Solves balanced shortest-lane masonry layout in O(n * lanes), stack-allocating
/// column height buffers for up to 16 lanes and precomputing the lane stride.
#[must_use]
pub fn solve_masonry(heights: &[f32], container_width: f32, lanes: u16, gap: f32) -> MasonryLayout {
    let safe_lanes = lanes.max(1);
    let lane_count = usize::from(safe_lanes);
    let safe_width = if container_width.is_finite() {
        container_width.max(0.0)
    } else {
        0.0
    };
    let safe_gap = if gap.is_finite() { gap.max(0.0) } else { 0.0 };
    #[allow(clippy::cast_precision_loss)]
    let total_gaps = safe_gap * (lane_count.saturating_sub(1) as f32);
    #[allow(clippy::cast_precision_loss)]
    let lane_width = ((safe_width - total_gaps).max(0.0)) / (lane_count as f32);

    let mut stack_heights = [0.0_f32; MAX_STACK_LANES];
    let mut heap_heights = Vec::new();
    let lane_heights: &mut [f32] = if lane_count <= MAX_STACK_LANES {
        &mut stack_heights[..lane_count]
    } else {
        heap_heights.resize(lane_count, 0.0);
        &mut heap_heights
    };

    let mut placements = Vec::with_capacity(heights.len());
    let total_height =
        solve_into_buffers(heights, lane_width, safe_gap, lane_heights, &mut placements);

    MasonryLayout {
        lanes: safe_lanes,
        lane_width,
        total_height,
        placements,
    }
}

fn solve_into_buffers(
    heights: &[f32],
    lane_width: f32,
    safe_gap: f32,
    lane_heights: &mut [f32],
    placements: &mut Vec<CardPlacement>,
) -> f32 {
    placements.clear();
    let lane_stride = lane_width + safe_gap;

    for (idx, &raw_h) in heights.iter().enumerate() {
        let h = if raw_h.is_finite() {
            raw_h.max(1.0)
        } else {
            1.0
        };
        let mut best_lane = 0_usize;
        let mut best_y = lane_heights[0];
        for (lane_idx, &lh) in lane_heights.iter().enumerate().skip(1) {
            if lh < best_y {
                best_y = lh;
                best_lane = lane_idx;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let x = (best_lane as f32) * lane_stride;
        let y = best_y;
        lane_heights[best_lane] = y + h + safe_gap;
        placements.push(CardPlacement {
            index: u32::try_from(idx).unwrap_or(u32::MAX),
            lane: u16::try_from(best_lane).unwrap_or(0),
            x,
            y,
            width: lane_width,
            height: h,
        });
    }

    lane_heights
        .iter()
        .copied()
        .fold(0.0_f32, f32::max)
        .max(0.0)
}

/// Returns indices of placements intersecting `[scroll_top - overscan, scroll_top + viewport_height + overscan]`.
#[must_use]
pub fn visible_indices(
    placements: &[CardPlacement],
    scroll_top: f32,
    viewport_height: f32,
    overscan: f32,
) -> Vec<u32> {
    if placements.is_empty()
        || !scroll_top.is_finite()
        || !viewport_height.is_finite()
        || viewport_height <= 0.0
    {
        return Vec::new();
    }
    let safe_overscan = if overscan.is_finite() {
        overscan.max(0.0)
    } else {
        0.0
    };
    let min_y = (scroll_top - safe_overscan).max(0.0);
    let max_y = scroll_top + viewport_height + safe_overscan;
    let mut out = Vec::with_capacity(placements.len().min(64));
    for p in placements {
        if p.y + p.height >= min_y && p.y <= max_y {
            out.push(p.index);
        }
    }
    out
}

/// Returns `true` when `next_ids` is a pure append onto `prev_ids` (no full relayout required).
#[must_use]
pub fn is_append_only(prev_ids: &[String], next_ids: &[String]) -> bool {
    next_ids.len() >= prev_ids.len() && prev_ids.iter().zip(next_ids.iter()).all(|(a, b)| a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stack_and_heap_lane_paths_produce_consistent_geometry() {
        let heights: Vec<f32> = (0_u16..40)
            .map(|i| 100.0 + f32::from((i * 37) % 120))
            .collect();
        let narrow = solve_masonry(&heights, 1200.0, 4, 12.0);
        assert_eq!(narrow.lanes, 4);
        assert_eq!(narrow.placements.len(), 40);
        assert!((narrow.lane_width - (1200.0 - 36.0) / 4.0).abs() < 1e-4);

        // Above MAX_STACK_LANES uses the heap fallback cleanly.
        let wide = solve_masonry(&heights, 4000.0, 20, 8.0);
        assert_eq!(wide.lanes, 20);
        assert_eq!(wide.placements.len(), 40);
        for (i, p) in wide.placements.iter().take(20).enumerate() {
            assert_eq!(usize::from(p.lane), i);
            assert!(p.y.abs() < f32::EPSILON);
        }
    }
}
