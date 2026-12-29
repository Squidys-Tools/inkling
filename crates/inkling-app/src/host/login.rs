//! Keeps the "open at login" switch and the system's login entry saying the same thing.
//!
//! Only the person's own library does this: a scratch or demo run must never leave a login
//! entry behind. The system can block, so callers run these off the render thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use inkling_app_state::state::{BackendEvent, FeedSender, SettingsState};
use rune::{LoginItemError, LoginItemStatus};

/// The calls into the system, swapped out by tests.
#[derive(Debug, Clone, Copy)]
pub(super) struct LoginSystem {
    pub(super) status: fn() -> LoginItemStatus,
    pub(super) set: fn(bool) -> Result<LoginItemStatus, LoginItemError>,
}

pub(super) const SYSTEM: LoginSystem = LoginSystem {
    status: rune::login_item_status,
    set: rune::set_login_item,
};

/// The switch for a session on the person's own library, showing what the system will do.
pub(super) fn for_library(own: bool, settings: &mut SettingsState) -> Option<Arc<LoginSwitch>> {
    let login = own.then(|| Arc::new(LoginSwitch::new(SYSTEM)))?;
    if let Some(on) = login.current() {
        settings.launch_at_login = on;
    }
    Some(login)
}

#[derive(Debug)]
pub(super) struct LoginSwitch {
    system: LoginSystem,
    wanted: AtomicBool,
    applying: Mutex<()>,
}

impl LoginSwitch {
    pub(super) fn new(system: LoginSystem) -> Self {
        Self {
            system,
            wanted: AtomicBool::new(false),
            applying: Mutex::new(()),
        }
    }

    /// Whether the system will open the app at login, or `None` where it can't say. The entry
    /// can be removed in the system's own settings, so this wins over what was last saved.
    pub(super) fn current(&self) -> Option<bool> {
        let status = (self.system.status)();
        status.is_supported().then(|| status.is_enabled())
    }

    /// Records the latest choice, ahead of [`Self::apply`].
    pub(super) fn want(&self, on: bool) {
        self.wanted.store(on, Ordering::SeqCst);
    }

    /// Asks the system for the latest choice, then puts the switch where the system ended up.
    pub(super) fn apply(&self, feed: &FeedSender) {
        // Quick flips run one at a time, and each asks for whatever was chosen last.
        let _turn = self.applying.lock().unwrap_or_else(PoisonError::into_inner);
        let on = self.wanted.load(Ordering::SeqCst);
        let problem = match (self.system.set)(on) {
            Ok(LoginItemStatus::RequiresApproval) => {
                Some("Allow Inkling under your system's login items.".to_owned())
            }
            Ok(_) => None,
            Err(err) => Some(format!("Couldn't change open at login: {err}")),
        };
        if let Some(problem) = problem {
            feed.send(BackendEvent::Problem(problem));
            feed.send(BackendEvent::LoginItem(self.current().unwrap_or(false)));
        }
    }
}

#[cfg(test)]
mod tests {
    use inkling_app_state::InklingApp;
    use inkling_app_state::state::BackendFeed;

    use super::*;

    /// What a switch set to `on` leaves the window showing, given a system that behaves so.
    fn flip(system: LoginSystem, on: bool) -> InklingApp {
        let (sender, feed) = BackendFeed::channel();
        let switch = LoginSwitch::new(system);
        switch.want(on);
        switch.apply(&sender);
        let mut app = InklingApp::new_empty();
        app.settings.launch_at_login = on;
        app.feed = Some(feed);
        app.apply_backend_events();
        app
    }

    #[test]
    fn a_switch_the_system_takes_stays_and_says_nothing() {
        let works = LoginSystem {
            status: || LoginItemStatus::Enabled,
            set: |_| Ok(LoginItemStatus::Enabled),
        };
        let app = flip(works, true);
        assert!(app.settings.launch_at_login);
        assert!(app.toast.is_none());
    }

    #[test]
    fn a_switch_the_system_refuses_goes_back_and_says_why() {
        let refuses = LoginSystem {
            status: || LoginItemStatus::Disabled,
            set: |_| Err(LoginItemError::Denied("policy".to_owned())),
        };
        let app = flip(refuses, true);
        assert!(!app.settings.launch_at_login);
        assert!(app.toast.is_some());

        let waits = LoginSystem {
            status: || LoginItemStatus::RequiresApproval,
            set: |_| Ok(LoginItemStatus::RequiresApproval),
        };
        let app = flip(waits, true);
        assert!(!app.settings.launch_at_login);
        assert!(app.toast.is_some());
    }

    #[test]
    fn a_system_that_cannot_say_leaves_the_saved_choice() {
        let unsupported = LoginSystem {
            status: || LoginItemStatus::Unsupported,
            set: |_| Ok(LoginItemStatus::Unsupported),
        };
        assert_eq!(LoginSwitch::new(unsupported).current(), None);
    }
}
