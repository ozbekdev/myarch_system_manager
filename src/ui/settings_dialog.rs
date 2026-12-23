use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, ApplicationWindow, Box as GtkBox, Button, DropDown, HeaderBar, Label, Orientation,
    ScrolledWindow, Switch, Window,
};

use crate::i18n::tr;
use crate::settings::{save_settings, AppSettings, Language, ThemeMode};
use crate::ui::icons::{self, icon_label, icon_title};

pub fn open_settings_dialog<FT, FL>(
    parent: &ApplicationWindow,
    settings: Rc<RefCell<AppSettings>>,
    on_theme_changed: FT,
    on_language_changed: FL,
) where
    FT: Fn(ThemeMode) + 'static,
    FL: Fn(Language) + 'static,
{
    let cur = settings.borrow().clone();
    let s = tr(cur.language);

    let dlg = Window::builder()
        .title(s.settings_title)
        .transient_for(parent)
        .modal(true)
        .default_width(480)
        .default_height(320)
        .resizable(true)
        .build();

    let header = HeaderBar::builder()
        .title_widget(&Label::builder().label(s.settings_title).css_classes(["title"]).build())
        .show_title_buttons(true)
        .build();
    dlg.set_titlebar(Some(&header));

    let root = GtkBox::new(Orientation::Vertical, 16);
    root.set_margin_top(18);
    root.set_margin_bottom(18);
    root.set_margin_start(18);
    root.set_margin_end(18);

    // Appearance & Language Card
    let appear_card = GtkBox::new(Orientation::Vertical, 12);
    appear_card.add_css_class("card");
    appear_card.append(&icon_title(icons::SETTINGS, s.appearance_title));

    let dark_row = GtkBox::new(Orientation::Horizontal, 12);
    dark_row.append(&icon_label(icons::MOON));
    dark_row.append(
        &Label::builder()
            .label(s.dark_mode_label)
            .hexpand(true)
            .halign(Align::Start)
            .build(),
    );
    let dark_switch = Switch::builder()
        .active(cur.theme == ThemeMode::Dark)
        .valign(Align::Center)
        .build();
    dark_row.append(&dark_switch);
    appear_card.append(&dark_row);

    let lang_row = GtkBox::new(Orientation::Horizontal, 12);
    lang_row.append(&icon_label(icons::TRANSLATE));
    lang_row.append(
        &Label::builder()
            .label(s.language_label)
            .hexpand(true)
            .halign(Align::Start)
            .build(),
    );
    let lang_dd = DropDown::from_strings(&[
        "O'zbekcha (ö, ç, ğ, ş)",
        "English",
        "Русский",
    ]);
    lang_dd.set_selected(match cur.language {
        Language::Uz => 0,
        Language::En => 1,
        Language::Ru => 2,
    });
    lang_row.append(&lang_dd);
    appear_card.append(&lang_row);
    root.append(&appear_card);

    let close_btn = Button::builder()
        .label(s.close_btn)
        .halign(Align::End)
        .build();
    root.append(&close_btn);

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .child(&root)
        .build();
    dlg.set_child(Some(&scroll));

    {
        let settings = settings.clone();
        dark_switch.connect_state_set(move |_, active| {
            let mode = if active { ThemeMode::Dark } else { ThemeMode::Light };
            {
                let mut st = settings.borrow_mut();
                st.theme = mode;
                let _ = save_settings(&st);
            }
            on_theme_changed(mode);
            glib::Propagation::Proceed
        });
    }

    {
        let settings = settings.clone();
        let dlg_close = dlg.clone();
        lang_dd.connect_selected_notify(move |dd| {
            let lang = match dd.selected() {
                0 => Language::Uz,
                2 => Language::Ru,
                _ => Language::En,
            };
            {
                let mut st = settings.borrow_mut();
                if st.language == lang {
                    return;
                }
                st.language = lang;
                let _ = save_settings(&st);
            }
            on_language_changed(lang);
            dlg_close.close();
        });
    }

    {
        let dlg = dlg.clone();
        close_btn.connect_clicked(move |_| dlg.close());
    }

    dlg.present();
}
