use inkling_updater::InstallTarget;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// Runtime configuration for the embedded desktop host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopConfig {
    pub library_directory: PathBuf,
    /// Folders that may hold an earlier inkling's library to bring into this one.
    pub earlier_libraries: Vec<PathBuf>,
    pub bind_addr: SocketAddr,
    /// Ports the browser extension looks on. The first free one is served as well as
    /// `bind_addr`. Empty where no extension should find this process.
    pub receiver_ports: Vec<u16>,
    pub fast_workers: usize,
    pub heavy_workers: usize,
    pub update_check_interval: Duration,
    pub check_updates_on_start: bool,
    /// The installed copy updates replace; `None` for a build that can't update itself.
    pub install_target: Option<InstallTarget>,
}

impl DesktopConfig {
    #[must_use]
    pub fn for_library(library_directory: PathBuf) -> Self {
        Self {
            earlier_libraries: vec![library_directory.clone()],
            library_directory,
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            receiver_ports: Vec::new(),
            fast_workers: 3,
            heavy_workers: 1,
            update_check_interval: inkling_updater::DEFAULT_CHECK_INTERVAL,
            check_updates_on_start: true,
            install_target: None,
        }
    }
}
