//! Item Detail workspace: Editorial Markdown Reader, Focus Note Editor,
//! Inspector with live Margin Note editor, and Quick Preview modal.

mod editor;
mod inspector;
mod note_page;
mod quick_preview;
mod source_actions;

pub use editor::item_detail_view;
pub use inspector::inspector_view;
pub use quick_preview::quick_preview_modal_view;
pub(crate) use source_actions::{open_link, web_link};
