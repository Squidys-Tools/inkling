//! Fast Rust/WASM virtualized masonry lane layout solver and stable incremental
//! search result merger.

mod ffi;
pub mod masonry;
pub mod search_merge;

pub use masonry::{
    CardPlacement, MasonryLayout, MasonryScratch, compute_lane_count, is_append_only,
    solve_masonry, visible_indices,
};
pub use search_merge::{
    ScoredSearchHit, merge_scored_search_hits, merge_stable_search_ids, merge_top_k_search_hits,
    top_k_search_hits,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn masonry_balances_shortest_lanes_and_culls_offscreen_cards() {
        let heights = vec![200.0, 120.0, 180.0, 100.0, 160.0, 140.0];
        let lanes = compute_lane_count(960.0, 240.0, 16.0);
        assert_eq!(lanes, 3);

        let layout = solve_masonry(&heights, 960.0, lanes, 16.0);
        assert_eq!(layout.placements.len(), 6);
        assert_eq!(layout.placements[0].lane, 0);
        assert_eq!(layout.placements[1].lane, 1);
        assert_eq!(layout.placements[2].lane, 2);
        // 4th card goes into shortest lane (lane 1, height 120 + 16 = 136).
        assert_eq!(layout.placements[3].lane, 1);

        let vis = visible_indices(&layout.placements, 0.0, 150.0, 0.0);
        assert!(vis.contains(&0));
        assert!(vis.contains(&1));
        assert!(vis.contains(&2));
    }

    #[test]
    fn handles_zero_width_containers_zero_columns_and_degenerate_inputs() {
        assert_eq!(compute_lane_count(0.0, 240.0, 16.0), 1);
        assert_eq!(compute_lane_count(-320.0, 240.0, 16.0), 1);
        assert_eq!(compute_lane_count(f32::NAN, 240.0, 16.0), 1);
        assert_eq!(compute_lane_count(960.0, 0.0, 16.0), 1);
        assert_eq!(compute_lane_count(960.0, 240.0, -240.0), 4);

        let layout = solve_masonry(&[200.0, 0.0, -40.0, f32::NAN], 0.0, 0, f32::NAN);
        assert_eq!(layout.lanes, 1);
        assert!((layout.lane_width - 0.0).abs() < f32::EPSILON);
        assert!(layout.total_height.is_finite() && layout.total_height >= 203.0);
        assert_eq!(layout.placements.len(), 4);
        for p in &layout.placements {
            assert!(p.x.is_finite() && p.y.is_finite());
            assert!(p.width.is_finite() && p.height.is_finite() && p.height >= 1.0);
        }
        assert_eq!(
            visible_indices(&layout.placements, f32::NAN, 100.0, 0.0),
            Vec::<u32>::new()
        );
    }

    #[test]
    fn stable_search_merge_keeps_shown_rows_in_place_and_drops_removed() {
        let shown = vec!["a".to_owned(), "b".to_owned()];
        let fresh = vec!["c".to_owned(), "a".to_owned(), "d".to_owned()];
        let removed: HashSet<String> = ["b".to_owned()].into_iter().collect();
        let merged = merge_stable_search_ids(&shown, &fresh, &removed);
        assert_eq!(merged, vec!["a", "c", "d"]);
    }
}
