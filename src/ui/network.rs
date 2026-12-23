use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Label, ListBox, ListBoxRow, Orientation, ScrolledWindow,
    SearchEntry, SelectionMode, SpinButton, ToggleButton,
};

use crate::i18n::tr;
use crate::models::{
    format_bytes, format_rate, AppNetUsage, NetLimitState, NetSnapshot, NetworkInterfaceStats,
    SocketConnection,
};
use crate::monitors::{apply_network_policy, NetMonitor};
use crate::settings::Language;
use crate::ui::helpers::render_net_interfaces;
use crate::ui::icons::{self, icon_button_content, icon_title};

pub struct NetworkTab {
    pub root: ScrolledWindow,
    net_if_container: GtkBox,
    app_net_list: ListBox,
    net_app_search: SearchEntry,
    conn_list: ListBox,
    conn_search: SearchEntry,
    only_selected_app_btn: ToggleButton,
    conn_count_lbl: Label,
    selected_net_pid: Rc<RefCell<Option<u32>>>,
    last_net_snap: Rc<RefCell<Option<NetSnapshot>>>,
}

impl NetworkTab {
    pub fn new(net_monitor: Rc<RefCell<NetMonitor>>, lang: Language) -> Self {
        let s = tr(lang);
        let root = GtkBox::new(Orientation::Vertical, 14);
        root.set_vexpand(true);
        root.set_margin_top(18);
        root.set_margin_bottom(18);
        root.set_margin_start(18);
        root.set_margin_end(18);

        // Interfaces summary card
        let net_if_card = GtkBox::new(Orientation::Vertical, 8);
        net_if_card.add_css_class("card");
        net_if_card.append(&icon_title(icons::GLOBAL, s.net_interfaces_title));
        let net_if_container = GtkBox::new(Orientation::Vertical, 6);
        net_if_card.append(&net_if_container);
        root.append(&net_if_card);

        // Application traffic & limiting card
        let apps_card = GtkBox::new(Orientation::Vertical, 10);
        apps_card.add_css_class("card");
        apps_card.set_vexpand(true);
        apps_card.append(&icon_title(icons::APPS, s.app_traffic_title));

        let apps_toolbar = GtkBox::new(Orientation::Horizontal, 10);
        let net_app_search = SearchEntry::builder()
            .placeholder_text(s.filter_apps_ph)
            .hexpand(true)
            .build();
        let limit_kbps_spin = SpinButton::with_range(10.0, 1_000_000.0, 50.0);
        limit_kbps_spin.set_value(500.0);
        limit_kbps_spin.set_tooltip_text(Some("Bandwidth limit in KB/s"));

        let limit_unit_lbl = Label::builder()
            .label("KB/s")
            .css_classes(["metric-sub"])
            .build();

        let limit_btn = Button::builder()
            .child(&icon_button_content(icons::SPEED, s.limit_speed))
            .css_classes(["warning-action"])
            .sensitive(false)
            .build();
        let block_btn = Button::builder()
            .child(&icon_button_content(icons::FORBID, s.block))
            .css_classes(["destructive-action"])
            .sensitive(false)
            .build();
        let unlimit_btn = Button::builder()
            .child(&icon_button_content(icons::REFRESH, s.unblock_reset))
            .sensitive(false)
            .build();

        apps_toolbar.append(&net_app_search);
        apps_toolbar.append(&limit_kbps_spin);
        apps_toolbar.append(&limit_unit_lbl);
        apps_toolbar.append(&limit_btn);
        apps_toolbar.append(&block_btn);
        apps_toolbar.append(&unlimit_btn);
        apps_card.append(&apps_toolbar);

        let net_control_status = Label::builder()
            .label(s.net_select_hint)
            .halign(Align::Start)
            .css_classes(["metric-sub"])
            .build();
        apps_card.append(&net_control_status);

        let app_net_header = make_app_net_row(
            "PID",
            "APPLICATION",
            "CONNS",
            "DOWNLOAD/s",
            "UPLOAD/s",
            "TOTAL RX",
            "TOTAL TX",
            "STATUS",
        );
        app_net_header.add_css_class("proc-header");
        apps_card.append(&app_net_header);

        let app_net_list = ListBox::builder()
            .selection_mode(SelectionMode::Single)
            .css_classes(["proc-list"])
            .build();
        let app_net_scroll = ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .min_content_height(120)
            .child(&app_net_list)
            .build();
        apps_card.append(&app_net_scroll);
        root.append(&apps_card);

        // Active connections card
        let conns_card = GtkBox::new(Orientation::Vertical, 10);
        conns_card.add_css_class("card");
        conns_card.set_vexpand(true);
        conns_card.append(&icon_title(icons::PULSE, s.active_conns_title));

        let conns_toolbar = GtkBox::new(Orientation::Horizontal, 10);
        let conn_search = SearchEntry::builder()
            .placeholder_text(s.filter_conns_ph)
            .hexpand(true)
            .build();
        let only_selected_app_btn = ToggleButton::builder()
            .label(s.selected_app_only)
            .build();
        let conn_count_lbl = Label::builder()
            .label("0 connections")
            .css_classes(["metric-sub", "mono"])
            .build();

        conns_toolbar.append(&conn_search);
        conns_toolbar.append(&only_selected_app_btn);
        conns_toolbar.append(&conn_count_lbl);
        conns_card.append(&conns_toolbar);

        let conn_header = make_conn_row(
            "PROTO",
            "PID",
            "APPLICATION",
            "LOCAL ADDRESS",
            "REMOTE ADDRESS",
            "STATE",
            "RX / TX",
        );
        conn_header.add_css_class("proc-header");
        conns_card.append(&conn_header);

        let conn_list = ListBox::builder()
            .selection_mode(SelectionMode::None)
            .css_classes(["proc-list"])
            .build();
        let conn_scroll = ScrolledWindow::builder()
            .vexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .min_content_height(120)
            .child(&conn_list)
            .build();
        conns_card.append(&conn_scroll);
        root.append(&conns_card);

        let selected_net_pid: Rc<RefCell<Option<u32>>> = Rc::new(RefCell::new(None));
        let last_net_snap: Rc<RefCell<Option<NetSnapshot>>> = Rc::new(RefCell::new(None));

        {
            let selected_net_pid = selected_net_pid.clone();
            let limit_btn = limit_btn.clone();
            let block_btn = block_btn.clone();
            let unlimit_btn = unlimit_btn.clone();
            let last_net_snap = last_net_snap.clone();
            let conn_list = conn_list.clone();
            let conn_search = conn_search.clone();
            let only_selected_app_btn = only_selected_app_btn.clone();
            let conn_count_lbl = conn_count_lbl.clone();

            app_net_list.connect_row_selected(move |_, row_opt| {
                let pid_opt = row_opt.and_then(|r| r.widget_name().parse::<u32>().ok());
                *selected_net_pid.borrow_mut() = pid_opt;
                let has_sel = pid_opt.is_some();
                limit_btn.set_sensitive(has_sel);
                block_btn.set_sensitive(has_sel);
                unlimit_btn.set_sensitive(has_sel);

                if only_selected_app_btn.is_active() {
                    if let Some(ref snap) = *last_net_snap.borrow() {
                        render_connections(
                            &conn_list,
                            &snap.connections,
                            &conn_search.text(),
                            pid_opt,
                            true,
                            &conn_count_lbl,
                        );
                    }
                }
            });
        }

        let spawn_policy = {
            let net_monitor = net_monitor.clone();
            let net_control_status = net_control_status.clone();
            move |pid: u32, policy: NetLimitState| {
                net_control_status.set_label(&format!("Applying {} to PID {}...", policy.label(), pid));
                let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
                let policy_clone = policy.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(apply_network_policy(pid, &policy_clone));
                });

                let net_monitor = net_monitor.clone();
                let net_control_status = net_control_status.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(60), move || {
                    match rx.try_recv() {
                        Ok(Ok(())) => {
                            net_monitor.borrow_mut().set_limit_state(pid, policy.clone());
                            net_control_status.set_label(&format!(
                                "Updated PID {}: {}",
                                pid,
                                policy.label()
                            ));
                            glib::ControlFlow::Break
                        }
                        Ok(Err(e)) => {
                            net_control_status
                                .set_label(&format!("Failed to update PID {}: {}", pid, e));
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            glib::ControlFlow::Break
                        }
                    }
                });
            }
        };

        {
            let selected_net_pid = selected_net_pid.clone();
            let limit_kbps_spin = limit_kbps_spin.clone();
            let spawn_policy = spawn_policy.clone();
            limit_btn.connect_clicked(move |_| {
                if let Some(pid) = *selected_net_pid.borrow() {
                    spawn_policy(pid, NetLimitState::LimitedKbps(limit_kbps_spin.value() as u64));
                }
            });
        }
        {
            let selected_net_pid = selected_net_pid.clone();
            let spawn_policy = spawn_policy.clone();
            block_btn.connect_clicked(move |_| {
                if let Some(pid) = *selected_net_pid.borrow() {
                    spawn_policy(pid, NetLimitState::Blocked);
                }
            });
        }
        {
            let selected_net_pid = selected_net_pid.clone();
            unlimit_btn.connect_clicked(move |_| {
                if let Some(pid) = *selected_net_pid.borrow() {
                    spawn_policy(pid, NetLimitState::Unlimited);
                }
            });
        }

        {
            let last_net_snap = last_net_snap.clone();
            let app_net_list = app_net_list.clone();
            let selected_net_pid = selected_net_pid.clone();
            net_app_search.connect_search_changed(move |entry| {
                if let Some(ref snap) = *last_net_snap.borrow() {
                    render_app_net_list(&app_net_list, &snap.apps, &entry.text(), &selected_net_pid);
                }
            });
        }
        {
            let last_net_snap = last_net_snap.clone();
            let conn_list = conn_list.clone();
            let selected_net_pid = selected_net_pid.clone();
            let only_selected_app_btn = only_selected_app_btn.clone();
            let conn_count_lbl = conn_count_lbl.clone();
            conn_search.connect_search_changed(move |entry| {
                if let Some(ref snap) = *last_net_snap.borrow() {
                    render_connections(
                        &conn_list,
                        &snap.connections,
                        &entry.text(),
                        *selected_net_pid.borrow(),
                        only_selected_app_btn.is_active(),
                        &conn_count_lbl,
                    );
                }
            });
        }
        {
            let last_net_snap = last_net_snap.clone();
            let conn_list = conn_list.clone();
            let conn_search = conn_search.clone();
            let selected_net_pid = selected_net_pid.clone();
            let conn_count_lbl = conn_count_lbl.clone();
            only_selected_app_btn.connect_toggled(move |btn| {
                if let Some(ref snap) = *last_net_snap.borrow() {
                    render_connections(
                        &conn_list,
                        &snap.connections,
                        &conn_search.text(),
                        *selected_net_pid.borrow(),
                        btn.is_active(),
                        &conn_count_lbl,
                    );
                }
            });
        }

        let root = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&root)
            .build();

        Self {
            root,
            net_if_container,
            app_net_list,
            net_app_search,
            conn_list,
            conn_search,
            only_selected_app_btn,
            conn_count_lbl,
            selected_net_pid,
            last_net_snap,
        }
    }

    pub fn update(&self, ifaces: &[NetworkInterfaceStats], net_snap: NetSnapshot) {
        render_net_interfaces(&self.net_if_container, ifaces);
        render_app_net_list(
            &self.app_net_list,
            &net_snap.apps,
            &self.net_app_search.text(),
            &self.selected_net_pid,
        );
        render_connections(
            &self.conn_list,
            &net_snap.connections,
            &self.conn_search.text(),
            *self.selected_net_pid.borrow(),
            self.only_selected_app_btn.is_active(),
            &self.conn_count_lbl,
        );
        *self.last_net_snap.borrow_mut() = Some(net_snap);
    }
}

fn make_app_net_row(
    pid: &str,
    name: &str,
    conns: &str,
    rx_rate: &str,
    tx_rate: &str,
    rx_tot: &str,
    tx_tot: &str,
    status: &str,
) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.append(&Label::builder().label(pid).width_chars(7).xalign(0.0).css_classes(["mono"]).build());
    row.append(
        &Label::builder()
            .label(name)
            .width_chars(20)
            .max_width_chars(20)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build(),
    );
    row.append(&Label::builder().label(conns).width_chars(7).xalign(1.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(rx_rate).width_chars(12).xalign(1.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(tx_rate).width_chars(12).xalign(1.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(rx_tot).width_chars(11).xalign(1.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(tx_tot).width_chars(11).xalign(1.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(status).hexpand(true).xalign(1.0).css_classes(["mono"]).build());
    row
}

fn make_conn_row(
    proto: &str,
    pid: &str,
    app: &str,
    local: &str,
    remote: &str,
    state: &str,
    traffic: &str,
) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.append(&Label::builder().label(proto).width_chars(6).xalign(0.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(pid).width_chars(7).xalign(0.0).css_classes(["mono"]).build());
    row.append(
        &Label::builder()
            .label(app)
            .width_chars(16)
            .max_width_chars(16)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build(),
    );
    row.append(
        &Label::builder()
            .label(local)
            .width_chars(24)
            .max_width_chars(24)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["mono"])
            .build(),
    );
    row.append(
        &Label::builder()
            .label(remote)
            .width_chars(24)
            .max_width_chars(24)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["mono"])
            .build(),
    );
    row.append(&Label::builder().label(state).width_chars(12).xalign(0.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(traffic).hexpand(true).xalign(1.0).css_classes(["mono"]).build());
    row
}

fn render_app_net_list(
    list: &ListBox,
    apps: &[AppNetUsage],
    query: &str,
    selected_pid: &Rc<RefCell<Option<u32>>>,
) {
    let q = query.trim().to_lowercase();
    let prev_sel = *selected_pid.borrow();

    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let mut row_to_select: Option<ListBoxRow> = None;
    for app in apps.iter().filter(|a| {
        q.is_empty() || a.name.to_lowercase().contains(&q) || a.pid.to_string().contains(&q)
    }) {
        let row_box = make_app_net_row(
            &app.pid.to_string(),
            &app.name,
            &app.connection_count.to_string(),
            &format!("↓ {}", format_rate(app.rx_bytes_per_sec)),
            &format!("↑ {}", format_rate(app.tx_bytes_per_sec)),
            &format_bytes(app.rx_bytes_total),
            &format_bytes(app.tx_bytes_total),
            &app.limit_state.label(),
        );
        let row = ListBoxRow::builder().child(&row_box).build();
        row.set_widget_name(&app.pid.to_string());
        if prev_sel == Some(app.pid) {
            row_to_select = Some(row.clone());
        }
        list.append(&row);
    }

    if let Some(row) = row_to_select {
        list.select_row(Some(&row));
    }
}

fn render_connections(
    list: &ListBox,
    conns: &[SocketConnection],
    query: &str,
    selected_pid: Option<u32>,
    only_selected_app: bool,
    count_lbl: &Label,
) {
    let q = query.trim().to_lowercase();
    let filtered: Vec<&SocketConnection> = conns
        .iter()
        .filter(|c| {
            if only_selected_app {
                if let Some(spid) = selected_pid {
                    if c.pid != Some(spid) {
                        return false;
                    }
                }
            }
            q.is_empty()
                || c.process_name.to_lowercase().contains(&q)
                || c.local_addr.to_lowercase().contains(&q)
                || c.remote_addr.to_lowercase().contains(&q)
                || c.state.to_lowercase().contains(&q)
                || c.protocol.to_lowercase().contains(&q)
                || c.pid.map(|p| p.to_string().contains(&q)).unwrap_or(false)
        })
        .collect();

    count_lbl.set_label(&format!("{} / {} connections", filtered.len(), conns.len()));

    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    for c in filtered.into_iter().take(200) {
        let pid_str = c
            .pid
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".to_string());
        let traffic = if c.rx_bytes > 0 || c.tx_bytes > 0 {
            format!("↓ {} / ↑ {}", format_bytes(c.rx_bytes), format_bytes(c.tx_bytes))
        } else {
            "-".to_string()
        };
        let row_box = make_conn_row(
            &c.protocol,
            &pid_str,
            &c.process_name,
            &c.local_addr,
            &c.remote_addr,
            &c.state,
            &traffic,
        );
        list.append(&ListBoxRow::builder().child(&row_box).build());
    }
}
