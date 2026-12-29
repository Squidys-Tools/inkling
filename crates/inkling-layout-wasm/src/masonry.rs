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

/// Reusable scratch workspace that eliminates heap allocations across resize relayouts
/// and per-frame virtualized scroll culling.
#[derive(Debug, Clone, Default)]
pub struct MasonryScratch {
    lanes: u16,
    lane_width: f32,
    total_height: f32,
    lane_heights: Vec<f32>,
    placements: Vec<CardPlacement>,
    visible: Vec<u32>,
}

impl MasonryScratch {
    /// Preallocates buffers for `card_capacity` placements and `lane_capacity` lanes.
    #[must_use]
    pub fn with_capacity(card_capacity: usize, lane_capacity: usize) -> Self {
        Self {
            lanes: 1,
            lane_width: 0.0,
            total_height: 0.0,
            lane_heights: Vec::with_capacity(lane_capacity),
            placements: Vec::with_capacity(card_capacity),
            visible: Vec::with_capacity(card_capacity.min(128)),
        }
    }

    /// Solves the masonry layout into the internal reusable buffers without reallocating
    /// once capacity is established.
    pub fn solve(&mut self, heights: &[f32], container_width: f32, lanes: u16, gap: f32) {
        let (safe_lanes, lane_width, safe_gap) = compute_grid_metrics(container_width, lanes, gap);
        let lane_count = usize::from(safe_lanes);
        self.lane_heights.clear();
        self.lane_heights.resize(lane_count, 0.0);
        if self.placements.capacity() < heights.len() {
            self.placements
                .reserve(heights.len() - self.placements.capacity());
        }
        self.lanes = safe_lanes;
        self.lane_width = lane_width;
        self.total_height = solve_into_buffers(
            heights,
            lane_width,
            safe_gap,
            &mut self.lane_heights,
            &mut self.placements,
        );
    }

    /// Computes visible card indices into the internal reusable `visible` buffer.
    pub fn visible_indices(
        &mut self,
        scroll_top: f32,
        viewport_height: f32,
        overscan: f32,
    ) -> &[u32] {
        collect_visible_indices_into(
            &self.placements,
            scroll_top,
            viewport_height,
            overscan,
            &mut self.visible,
        );
        &self.visible
    }

    #[must_use]
    pub const fn lanes(&self) -> u16 {
        self.lanes
    }

    #[must_use]
    pub const fn lane_width(&self) -> f32 {
        self.lane_width
    }

    #[must_use]
    pub const fn total_height(&self) -> f32 {
        self.total_height
    }

    #[must_use]
    pub fn placements(&self) -> &[CardPlacement] {
        &self.placements
    }
}

#[inline]
fn compute_grid_metrics(container_width: f32, lanes: u16, gap: f32) -> (u16, f32, f32) {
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
    (safe_lanes, lane_width, safe_gap)
}

/// Solves balanced shortest-lane masonry layout in O(n * lanes), stack-allocating
/// column height buffers for up to 16 lanes and precomputing the lane stride.
#[must_use]
pub fn solve_masonry(heights: &[f32], container_width: f32, lanes: u16, gap: f32) -> MasonryLayout {
    let (safe_lanes, lane_width, safe_gap) = compute_grid_metrics(container_width, lanes, gap);
    let lane_count = usize::from(safe_lanes);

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

/// Finds the lowest-index shortest lane using a tight branchless-friendly scan.
#[inline]
#[must_use]
fn shortest_lane(lane_heights: &[f32]) -> (usize, f32) {
    let mut best_lane = 0_usize;
    let mut best_y = lane_heights[0];
    for (offset, &lh) in lane_heights[1..].iter().enumerate() {
        let is_shorter = lh < best_y;
        best_y = if is_shorter { lh } else { best_y };
        best_lane = if is_shorter { offset + 1 } else { best_lane };
    }
    (best_lane, best_y)
}

fn solve_into_buffers(
    heights: &[f32],
    lane_width: f32,
    safe_gap: f32,
    lane_heights: &mut [f32],
    placements: &mut Vec<CardPlacement>,
) -> f32 {
    placements.clear();

    // Fast-path single-lane grids (mobile / narrow containers): zero lane scanning.
    if lane_heights.len() == 1 {
        let mut y = 0.0_f32;
        for (idx, &raw_h) in heights.iter().enumerate() {
            let h = if raw_h.is_finite() {
                raw_h.max(1.0)
            } else {
                1.0
            };
            placements.push(CardPlacement {
                index: u32::try_from(idx).unwrap_or(u32::MAX),
                lane: 0,
                x: 0.0,
                y,
                width: lane_width,
                height: h,
            });
            y += h + safe_gap;
        }
        lane_heights[0] = y;
        return y.max(0.0);
    }

    let lane_stride = lane_width + safe_gap;
    let lane_count = lane_heights.len();
    placements.reserve(heights.len());
    if lane_count <= MAX_STACK_LANES {
        let mut lane_x_stack = [0.0_f32; MAX_STACK_LANES];
        for (lane, slot) in lane_x_stack[..lane_count].iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            {
                *slot = (lane as f32) * lane_stride;
            }
        }
        let lane_x = &lane_x_stack[..lane_count];
        placements.extend(heights.iter().enumerate().map(|(idx, &raw_h)| {
            let h = if raw_h.is_finite() {
                raw_h.max(1.0)
            } else {
                1.0
            };
            let (best_lane, y) = shortest_lane(lane_heights);
            lane_heights[best_lane] = y + h + safe_gap;
            #[allow(clippy::cast_possible_truncation)]
            CardPlacement {
                index: idx.min(u32::MAX as usize) as u32,
                lane: best_lane as u16,
                x: lane_x[best_lane],
                y,
                width: lane_width,
                height: h,
            }
        }));
    } else {
        placements.extend(heights.iter().enumerate().map(|(idx, &raw_h)| {
            let h = if raw_h.is_finite() {
                raw_h.max(1.0)
            } else {
                1.0
            };
            let (best_lane, y) = shortest_lane(lane_heights);
            #[allow(clippy::cast_precision_loss)]
            let x = (best_lane as f32) * lane_stride;
            lane_heights[best_lane] = y + h + safe_gap;
            CardPlacement {
                index: u32::try_from(idx).unwrap_or(u32::MAX),
                lane: u16::try_from(best_lane).unwrap_or(0),
                x,
                y,
                width: lane_width,
                height: h,
            }
        }));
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
    let mut out = Vec::with_capacity(placements.len().min(64));
    collect_visible_indices_into(placements, scroll_top, viewport_height, overscan, &mut out);
    out
}

fn collect_visible_indices_into(
    placements: &[CardPlacement],
    scroll_top: f32,
    viewport_height: f32,
    overscan: f32,
    out: &mut Vec<u32>,
) {
    out.clear();
    if placements.is_empty()
        || !scroll_top.is_finite()
        || !viewport_height.is_finite()
        || viewport_height <= 0.0
    {
        return;
    }
    let safe_overscan = if overscan.is_finite() {
        overscan.max(0.0)
    } else {
        0.0
    };
    let min_y = (scroll_top - safe_overscan).max(0.0);
    let max_y = scroll_top + viewport_height + safe_overscan;
    for p in placements {
        if p.y + p.height >= min_y && p.y <= max_y {
            out.push(p.index);
        }
    }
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
    fn shortest_lane_breaks_ties_leftmost_and_single_lane_fast_path_matches() {
        assert_eq!(shortest_lane(&[120.0]), (0, 120.0));
        assert_eq!(shortest_lane(&[100.0, 100.0, 100.0]), (0, 100.0));
        assert_eq!(shortest_lane(&[200.0, 150.0, 150.0, 180.0]), (1, 150.0));
        assert_eq!(shortest_lane(&[200.0, 180.0, 160.0, 90.0]), (3, 90.0));

        let heights = [100.0, 150.0, 75.0, 200.0];
        let single = solve_masonry(&heights, 360.0, 1, 12.0);
        assert_eq!(single.lanes, 1);
        assert_eq!(single.placements.len(), 4);
        assert!((single.placements[0].y - 0.0).abs() < f32::EPSILON);
        assert!((single.placements[1].y - 112.0).abs() < f32::EPSILON);
        assert!((single.placements[2].y - 274.0).abs() < f32::EPSILON);
        assert!((single.placements[3].y - 361.0).abs() < f32::EPSILON);
        assert!((single.total_height - 573.0).abs() < f32::EPSILON);
    }

    #[test]
    fn masonry_scratch_reuses_buffers_across_resizes_and_scrolls() {
        let heights: Vec<f32> = (0_u16..120)
            .map(|i| 80.0 + f32::from((i * 29) % 140))
            .collect();
        let mut scratch = MasonryScratch::with_capacity(120, 8);
        scratch.solve(&heights, 1024.0, 4, 16.0);

        let placements_ptr = scratch.placements().as_ptr();
        let placements_cap = scratch.placements.capacity();
        let lanes_ptr = scratch.lane_heights.as_ptr();

        for (width, lanes) in [(800.0, 3), (1440.0, 6), (640.0, 2), (1280.0, 5)] {
            scratch.solve(&heights, width, lanes, 16.0);
            let expected = solve_masonry(&heights, width, lanes, 16.0);
            assert_eq!(scratch.lanes(), expected.lanes);
            assert!((scratch.lane_width() - expected.lane_width).abs() < f32::EPSILON);
            assert!((scratch.total_height() - expected.total_height).abs() < f32::EPSILON);
            assert_eq!(scratch.placements(), expected.placements.as_slice());
            assert_eq!(scratch.placements().as_ptr(), placements_ptr);
            assert_eq!(scratch.placements.capacity(), placements_cap);
            assert_eq!(scratch.lane_heights.as_ptr(), lanes_ptr);

            let vis = scratch.visible_indices(300.0, 600.0, 100.0).to_vec();
            assert_eq!(
                vis,
                visible_indices(&expected.placements, 300.0, 600.0, 100.0)
            );
        }
    }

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
