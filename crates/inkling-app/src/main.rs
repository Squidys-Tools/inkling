//! Native Inkling desktop binary powered by Anomaly Rune.

#![forbid(unsafe_code)]

use inkling_app::{app_spec, build_native_menu_items, default_init, platform};
use rune::App;

fn main() {
    let mut app = App::new(app_spec(default_init))
        .chrome(platform::window_chrome(platform::current_platform()));
    for item in build_native_menu_items() {
        app = app.menu_item(item);
    }
    app.run();
}
