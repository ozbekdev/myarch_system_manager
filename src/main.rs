mod i18n;
mod models;
mod monitors;
mod settings;
mod ui;

use gtk4::prelude::*;
use gtk4::Application;

fn main() {
    let app = Application::builder()
        .application_id("org.anvar.SystemManager")
        .build();

    app.connect_activate(ui::build_ui);
    app.run();
}
