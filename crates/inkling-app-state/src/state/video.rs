//! The player for the open item, when it is a saved video.

use std::path::PathBuf;
use std::sync::Arc;

use inkling_protocol::{ItemKind, LibraryCard};
use rune::{Player, PlayerState, Waker};

/// The saved file behind a video's card, inside the library.
#[must_use]
pub fn video_path(card: &LibraryCard) -> Option<&str> {
    (ItemKind::parse_or_default(&card.kind) == ItemKind::Video)
        .then_some(card.local_asset_path.as_deref())
        .flatten()
}

#[derive(Default)]
pub struct VideoStage {
    waker: Option<Waker>,
    open: Option<(String, Player)>,
}

impl std::fmt::Debug for VideoStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoStage")
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl VideoStage {
    /// `waker` redraws the window when the player has something new to say.
    pub fn start(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Readies `file`, known to the view as `path`, paused and with its sound on.
    pub fn open(&mut self, path: &str, file: PathBuf) {
        if self.player(path).is_some() {
            return;
        }
        let player = Player::file(file);
        if let Some(waker) = &self.waker {
            player.set_waker(Arc::clone(waker));
        }
        player.set_muted(false);
        player.preload();
        self.open = Some((path.to_owned(), player));
    }

    /// Stops and lets go of the video known as `path`.
    pub fn close(&mut self, path: &str) {
        if self.player(path).is_some() {
            self.pause();
            self.open = None;
        }
    }

    pub fn pause(&self) {
        if let Some((_, player)) = &self.open {
            player.pause();
        }
    }

    #[must_use]
    pub fn player(&self, path: &str) -> Option<&Player> {
        self.open
            .as_ref()
            .filter(|(open, _)| open == path)
            .map(|(_, player)| player)
    }

    /// Whether the time shown beside the video is moving.
    #[must_use]
    pub fn playing(&self) -> bool {
        self.open.as_ref().is_some_and(|(_, player)| {
            player.is_playing() && !matches!(player.state(), PlayerState::Failed(_))
        })
    }
}
