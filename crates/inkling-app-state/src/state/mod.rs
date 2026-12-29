//! Root state machine for Inkling's native Anomaly Rune desktop client,
//! split into core app state, mutations, capture forms, library store, navigation, and settings.

mod app;
mod backup;
pub mod capture;
mod capture_submit;
mod card_menu;
pub mod commands;
pub mod library;
mod link_import;
pub mod live;
mod mutations;
pub mod navigation;
mod paste;
pub mod pictures;
pub mod settings;

pub use app::{InklingApp, ToastNotice};
pub use capture::{CaptureForm, NewSpaceForm, kind_name};
pub use card_menu::CardMenu;
pub use commands::{ALL_COMMANDS, CommandEntry, CommandId, matching_commands};
pub use library::{CardSize, KindFilter, LibraryAnswer, LibraryStore};
pub use link_import::{ImportPlan, count_links};
pub use live::{BackendEvent, BackendFeed, FeedSender, ItemUpdate, LinkTarget};
pub use navigation::{CaptureTab, DeleteTarget, ModalKind, Route, SettingsTab};
pub use pictures::{Pictures, picture_path};
pub use settings::{
    ReaderWidth, SettingsState, UpdateChannel, UpdateNotice, UpdateOffer, UpdateStage,
};

use app::now_epoch_ms;
