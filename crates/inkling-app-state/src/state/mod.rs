//! Root state machine for Inkling's native Anomaly Rune desktop client,
//! split into core app state, mutations, capture forms, library store, navigation, and settings.

mod ai_apps;
mod app;
mod backup;
mod blot;
pub mod capture;
mod capture_submit;
mod card_menu;
pub mod commands;
mod filing;
mod grid_keys;
pub mod library;
mod link_import;
pub mod live;
mod mutations;
pub mod navigation;
mod paste;
pub mod pdf;
pub mod pictures;
pub mod settings;
mod shuffle;
pub mod video;
pub mod window;

pub use ai_apps::{AiApp, AiApps};
pub use app::{DeletedSpace, InklingApp, ToastNotice};
pub use capture::{CaptureForm, NewSpaceForm, kind_name};
pub use card_menu::{CardMenu, SpaceMenu};
pub use commands::{ALL_COMMANDS, CommandEntry, CommandId, matching_commands};
pub use filing::{CardDrag, SpaceDrag};
pub use grid_keys::{CardPlace, GridMove};
pub use library::{CardSize, KindFilter, LibraryAnswer, LibraryStore};
pub use link_import::{ImportPlan, count_links};
pub use live::{BackendEvent, BackendFeed, FeedSender, ItemUpdate, LinkTarget};
pub use mutations::task_markers;
pub use navigation::{CaptureTab, DeleteTarget, ModalKind, Route, SettingsTab};
pub use pdf::{PdfReader, pdf_path};
pub use pictures::{Pictures, picture_path};
pub use settings::{
    ReaderWidth, SettingsState, UpdateChannel, UpdateNotice, UpdateOffer, UpdateStage,
};
pub use shuffle::{RUN_LENGTH, ShuffleRun};
pub use video::{VideoStage, video_path};
pub use window::{WINDOW_SETTING, decode_window};

use app::now_epoch_ms;
