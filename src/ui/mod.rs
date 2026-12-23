pub mod charts;
pub mod helpers;
pub mod icons;
pub mod network;
pub mod overview;
pub mod processes;
pub mod settings_dialog;
pub mod storage;

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, HeaderBar, Label,
    Orientation, Stack, StackSwitcher, ToggleButton,
};

use crate::i18n::tr;
use crate::monitors::{NetMonitor, SystemMonitor};
use crate::settings::{load_settings, AppSettings, ThemeMode};
use crate::ui::helpers::attach_header_double_click;
use crate::ui::icons::icon_button_content;
use crate::ui::network::NetworkTab;
use crate::ui::overview::OverviewTab;
use crate::ui::processes::ProcessesTab;
use crate::ui::settings_dialog::open_settings_dialog;
use crate::ui::storage::StorageTab;

pub fn build_ui(app: &Application) {
    let provider = Rc::new(CssProvider::new());
    let settings = Rc::new(RefCell::new(load_settings()));

    apply_css_theme(&provider, settings.borrow().theme);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            provider.as_ref(),
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let window = ApplicationWindow::builder()
        .application(app)
        .title(tr(settings.borrow().language).app_title)
        .icon_name("org.anvar.SystemManager")
        .default_width(1160)
        .default_height(780)
        .resizable(true)
        .build();
    window.set_size_request(420, 340);

    show_dashboard(&window, settings, provider);
    window.present();
}

fn apply_css_theme(provider: &CssProvider, theme: ThemeMode) {
    match theme {
        ThemeMode::Dark => provider.load_from_string(include_str!("../style.css")),
        ThemeMode::Light => provider.load_from_string(include_str!("../style_light.css")),
    }
}

fn show_dashboard(
    window: &ApplicationWindow,
    settings: Rc<RefCell<AppSettings>>,
    provider: Rc<CssProvider>,
) {
    let st = settings.borrow().clone();
    let s = tr(st.language);
    window.set_title(Some(s.app_title));

    let monitor = Rc::new(RefCell::new(SystemMonitor::new()));
    let net_monitor = Rc::new(RefCell::new(NetMonitor::new()));
    let sys_info = monitor.borrow().info.clone();

    let stack = Stack::builder()
        .hhomogeneous(false)
        .vhomogeneous(false)
        .transition_type(gtk4::StackTransitionType::Crossfade)
        .transition_duration(150)
        .build();
    let switcher = StackSwitcher::builder().stack(&stack).build();

    let pause_btn = ToggleButton::builder()
        .child(&icon_button_content(icons::PAUSE, s.pause))
        .build();
    {
        let pause_lbl = s.pause;
        let resume_lbl = s.resume;
        pause_btn.connect_toggled(move |btn| {
            if btn.is_active() {
                btn.set_child(Some(&icon_button_content(icons::PLAY, resume_lbl)));
            } else {
                btn.set_child(Some(&icon_button_content(icons::PAUSE, pause_lbl)));
            }
        });
    }

    let settings_btn = Button::builder()
        .child(&icon_button_content(icons::SETTINGS, s.settings))
        .build();

    let title_row = GtkBox::new(Orientation::Horizontal, 10);
    title_row.append(&icons::icon_label(icons::DASHBOARD));
    let title_box = GtkBox::new(Orientation::Vertical, 0);
    title_box.append(
        &Label::builder()
            .label(s.app_title)
            .halign(gtk4::Align::Start)
            .css_classes(["title"])
            .build(),
    );
    title_box.append(
        &Label::builder()
            .label(&format!("{} • Linux {}", sys_info.hostname, sys_info.kernel))
            .halign(gtk4::Align::Start)
            .css_classes(["subtitle"])
            .build(),
    );
    title_row.append(&title_box);

    let header = HeaderBar::builder()
        .title_widget(&switcher)
        .show_title_buttons(true)
        .build();
    header.pack_start(&title_row);
    header.pack_end(&settings_btn);
    header.pack_end(&pause_btn);
    attach_header_double_click(&header, window);

    let dark_mode = st.theme == ThemeMode::Dark;
    let overview_tab = Rc::new(OverviewTab::new(&sys_info, st.language, dark_mode));
    let processes_tab = Rc::new(ProcessesTab::new(st.language));
    let storage_tab = Rc::new(StorageTab::new(st.language));
    let network_tab = Rc::new(NetworkTab::new(net_monitor.clone(), st.language));

    stack.add_titled(&overview_tab.root, Some("overview"), s.tab_overview);
    stack.add_titled(&processes_tab.root, Some("processes"), s.tab_processes);
    stack.add_titled(&storage_tab.root, Some("storage"), s.tab_storage);
    stack.add_titled(&network_tab.root, Some("network"), s.tab_network);

    window.set_titlebar(Some(&header));
    window.set_child(Some(&stack));

    let is_stopped = Rc::new(RefCell::new(false));

    {
        let window = window.clone();
        let settings = settings.clone();
        let provider = provider.clone();
        let overview_tab = overview_tab.clone();
        let is_stopped = is_stopped.clone();
        settings_btn.connect_clicked(move |_| {
            let provider_theme = provider.clone();
            let overview_theme = overview_tab.clone();
            let win_lang = window.clone();
            let settings_lang = settings.clone();
            let provider_lang = provider.clone();
            let stopped_lang = is_stopped.clone();
            open_settings_dialog(
                &window,
                settings.clone(),
                move |theme| {
                    apply_css_theme(&provider_theme, theme);
                    overview_theme.set_dark_mode(theme == ThemeMode::Dark);
                },
                move |_lang| {
                    *stopped_lang.borrow_mut() = true;
                    show_dashboard(&win_lang, settings_lang.clone(), provider_lang.clone());
                },
            );
        });
    }

    let update_ui = {
        let monitor = monitor.clone();
        let net_monitor = net_monitor.clone();
        let pause_btn = pause_btn.clone();
        let is_stopped = is_stopped.clone();
        let stack = stack.clone();
        let overview_tab = overview_tab.clone();
        let processes_tab = processes_tab.clone();
        let storage_tab = storage_tab.clone();
        let network_tab = network_tab.clone();

        move || -> glib::ControlFlow {
            if *is_stopped.borrow() {
                return glib::ControlFlow::Break;
            }
            if pause_btn.is_active() {
                return glib::ControlFlow::Continue;
            }

            let snap = monitor.borrow_mut().sample();
            let active = stack.visible_child_name();
            let active_name = active.as_deref().unwrap_or("overview");

            overview_tab.update(&snap);

            match active_name {
                "processes" => processes_tab.update(snap.processes),
                "storage" => storage_tab.update(&snap.disks, &snap.disk_io),
                "network" => {
                    let net_snap = net_monitor.borrow_mut().sample();
                    network_tab.update(&snap.net_interfaces, net_snap);
                }
                _ => {}
            }
            glib::ControlFlow::Continue
        }
    };

    {
        let snap = monitor.borrow_mut().sample();
        let net_snap = net_monitor.borrow_mut().sample();
        overview_tab.update(&snap);
        storage_tab.update(&snap.disks, &snap.disk_io);
        network_tab.update(&snap.net_interfaces, net_snap);
        processes_tab.update(snap.processes);
    }

    glib::timeout_add_local(std::time::Duration::from_secs(1), move || update_ui());
}
