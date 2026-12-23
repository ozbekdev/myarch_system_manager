use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, GestureClick, HeaderBar, Label, Orientation,
    ProgressBar,
};

use crate::models::{format_bytes, format_rate, NetworkInterfaceStats};

pub fn attach_header_double_click(header: &HeaderBar, window: &ApplicationWindow) {
    let gesture = GestureClick::new();
    gesture.set_button(gdk::BUTTON_PRIMARY);
    let win = window.clone();
    gesture.connect_pressed(move |_, n_press, _, _| {
        if n_press == 2 {
            if win.is_maximized() {
                win.unmaximize();
            } else {
                win.maximize();
            }
        }
    });
    header.add_controller(gesture);
}

pub fn apply_usage_class(bar: &ProgressBar, pct: f64, is_mem: bool) {
    bar.remove_css_class("bar-warn");
    bar.remove_css_class("bar-crit");
    if is_mem {
        bar.add_css_class("bar-mem");
    }
    if pct >= 85.0 {
        bar.remove_css_class("bar-mem");
        bar.add_css_class("bar-crit");
    } else if pct >= 65.0 {
        bar.remove_css_class("bar-mem");
        bar.add_css_class("bar-warn");
    }
}

pub fn clear_box(container: &GtkBox) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

pub fn render_net_interfaces(container: &GtkBox, ifaces: &[NetworkInterfaceStats]) {
    clear_box(container);
    if ifaces.is_empty() {
        container.append(
            &Label::builder()
                .label("No network interfaces found.")
                .halign(Align::Start)
                .build(),
        );
        return;
    }
    for iface in ifaces {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let name = Label::builder()
            .label(&iface.name)
            .hexpand(true)
            .halign(Align::Start)
            .css_classes(["mono"])
            .build();
        let stats = Label::builder()
            .label(&format!(
                "↓ {} (tot {})   ↑ {} (tot {})",
                format_rate(iface.rx_bytes_per_sec),
                format_bytes(iface.rx_bytes_total),
                format_rate(iface.tx_bytes_per_sec),
                format_bytes(iface.tx_bytes_total),
            ))
            .halign(Align::End)
            .css_classes(["metric-sub", "mono"])
            .build();
        row.append(&name);
        row.append(&stats);
        container.append(&row);
    }
}
