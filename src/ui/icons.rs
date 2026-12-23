use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Label, Orientation};

pub const CPU: &str = "\u{ebf0}";
pub const MEMORY: &str = "\u{ec16}";
pub const DASHBOARD: &str = "\u{ec12}";
pub const PULSE: &str = "\u{f035}";
pub const LINE_CHART: &str = "\u{eeab}";
pub const APPS: &str = "\u{ea42}";
pub const HARD_DRIVE: &str = "\u{edf9}";
pub const FOLDER: &str = "\u{ed6a}";
pub const FILE: &str = "\u{eceb}";
pub const GLOBAL: &str = "\u{edcf}";
pub const PAUSE: &str = "\u{efd8}";
pub const PLAY: &str = "\u{f00b}";
pub const SETTINGS: &str = "\u{f0e6}";
pub const MOON: &str = "\u{ef75}";
pub const TRANSLATE: &str = "\u{f226}";
pub const STOP_CIRCLE: &str = "\u{f19f}";
pub const CLOSE_CIRCLE: &str = "\u{eb97}";
pub const SPEED: &str = "\u{f177}";
pub const FORBID: &str = "\u{ed95}";
pub const REFRESH: &str = "\u{f064}";
pub const ARROW_RIGHT: &str = "\u{ea6e}";
pub const ARROW_DOWN: &str = "\u{ea4e}";

pub fn icon_label(glyph: &str) -> Label {
    Label::builder()
        .label(glyph)
        .valign(Align::Center)
        .css_classes(["ri-icon"])
        .build()
}

pub fn icon_title(glyph: &str, text: &str) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.set_halign(Align::Start);
    row.append(&icon_label(glyph));
    row.append(
        &Label::builder()
            .label(text)
            .halign(Align::Start)
            .css_classes(["card-title"])
            .build(),
    );
    row
}

pub fn icon_button_content(glyph: &str, text: &str) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 6);
    row.set_halign(Align::Center);
    row.append(&icon_label(glyph));
    row.append(&Label::new(Some(text)));
    row
}
