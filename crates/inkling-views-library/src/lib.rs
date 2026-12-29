//! Library workspace views: all 9 editorial card renderers, shortest-lane masonry grid,
//! Item Detail + Focus Note Editor + Markdown Reader + Inspector, and Shuffle deck.

#![forbid(unsafe_code)]

pub mod card_menu;
pub mod cards;
pub mod detail;
pub mod library_grid;
pub mod shuffle;

pub use card_menu::card_menu_el;
pub use cards::{add_tile_el, estimate_card_height, library_card_el, picture_frame};
pub use detail::{inspector_view, item_detail_view, quick_preview_modal_view};
pub use library_grid::library_grid_view;
pub use shuffle::shuffle_view;
