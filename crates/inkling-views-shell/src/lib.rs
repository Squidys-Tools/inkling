//! Application shell, Sidebar, Search Topbar, native OS menus + Dock menu,
//! Capture/New Space/Settings/About/Shortcuts modals, and Onboarding flow.

#![forbid(unsafe_code)]

pub mod about;
pub mod capture;
pub mod confirm_delete;
pub mod confirm_import;
pub mod keymap;
pub mod menu;
pub mod onboarding;
#[cfg(not(target_arch = "wasm32"))]
pub mod screenshot;
pub mod settings;
pub mod shell;
pub mod shortcuts;
pub mod sidebar;
pub mod topbar;

pub use keymap::on_key;
pub use menu::{MENU_DESCRIPTORS, MenuDescriptor, build_native_menu_items};
pub use shell::root_view;
