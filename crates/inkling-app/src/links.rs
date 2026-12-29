//! `inkling://` links: what the browser extension falls back to, and what other apps and pages
//! use to save into the library or point at something in it.

use inkling_app_state::state::{BackendEvent, FeedSender, LinkTarget};
use inkling_server::AppState;
use inkling_server::deeplink::{OpenedLink, open_deep_link};

/// The app's name to the system, the same as the app it replaces.
pub const APP_ID: &str = "dev.getinkling.desktop";

/// Makes this build the one the system opens `inkling://` links with. Development builds leave
/// the system alone.
pub fn register<S: 'static>(window: &rune::AppHandle<S>) {
    if !cfg!(debug_assertions) {
        drop(window.register_url_scheme(inkling_deeplink::DEEPLINK_SCHEME));
    }
}

/// Saves what `url` carries and tells the window what to show for it.
pub async fn open(state: AppState, url: String, feed: FeedSender) {
    let event = match open_deep_link(&state, &url).await {
        Ok(opened) => BackendEvent::Link(target(opened)),
        Err(err) => {
            // The link itself is not logged: it carries what the person was saving.
            tracing::warn!("a link could not be opened: {err}");
            BackendEvent::Problem("Couldn't open that inkling link.".to_owned())
        }
    };
    feed.send(event);
}

fn target(opened: OpenedLink) -> LinkTarget {
    match (opened.action, opened.target) {
        ("open-item", Some(id)) => LinkTarget::Item(id),
        (_, Some(id)) if opened.existing => LinkTarget::Item(id),
        ("open-space", Some(id)) => LinkTarget::Space(id),
        ("focus-search", query) => LinkTarget::Search(query),
        _ => LinkTarget::Saved,
    }
}
