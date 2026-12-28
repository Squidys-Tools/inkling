//! Item Detail workspace: Editorial Markdown Reader, Focus Note Editor,
//! Inspector with live Margin Note editor, and Quick Preview modal.

mod editor;
mod inspector;
mod quick_preview;

pub use editor::item_detail_view;
pub use inspector::inspector_view;
pub use quick_preview::quick_preview_modal_view;
