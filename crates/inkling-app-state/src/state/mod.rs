//! Root state machine for Inkling's native Anomaly Rune desktop client,
//! split into core app state, mutations, capture forms, library store, navigation, and settings.

mod app;
pub mod capture;
mod capture_submit;
pub mod library;
mod mutations;
pub mod navigation;
pub mod settings;

pub use app::{InklingApp, ToastNotice};
pub use capture::{CaptureForm, NewSpaceForm};
pub use library::{CardSize, KindFilter, LibraryStore};
pub use navigation::{CaptureTab, ModalKind, Route, SettingsTab};
pub use settings::{ReaderWidth, SettingsState, UpdateChannel, UpdateOffer};

use app::now_epoch_ms;
