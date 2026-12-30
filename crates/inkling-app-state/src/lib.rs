//! Pure application state machines, SQLite persistence bridge, demo library seed,
//! and platform chrome/shortcut helpers for Inkling's Rune desktop client.

#![forbid(unsafe_code)]

pub mod backend;
pub mod bom;
pub mod platform;
pub mod rich_note;
pub mod state;

pub use backend::{PersistenceSink, demo_library_store};
#[cfg(not(target_arch = "wasm32"))]
pub use backend::{SqlitePersistenceSink, arc_sqlite_sink, snapshot_from_db};
pub use bom::workspace_bom;
pub use platform::{PlatformKind, current_platform, format_shortcut, window_chrome};
pub use state::{
    ALL_COMMANDS, CaptureForm, CaptureTab, CardDrag, CardMenu, CardPlace, CardSize, CommandEntry,
    CommandId, DeleteTarget, GridMove, ImportPlan, InklingApp, KindFilter, LibraryAnswer,
    LibraryStore, ModalKind, NewSpaceForm, PdfReader, Pictures, ReaderWidth, Route, SettingsState,
    SettingsTab, SpaceDrag, SpaceMenu, ToastNotice, UpdateChannel, UpdateNotice, UpdateOffer,
    UpdateStage, VideoStage, count_links, kind_name, matching_commands, pdf_path, picture_path,
    task_markers, video_path,
};
