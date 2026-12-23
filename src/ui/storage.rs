use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Label, Orientation, ProgressBar, ScrolledWindow, ToggleButton,
};

use crate::i18n::tr;
use crate::models::{format_bytes, format_rate, DiskIoStats, DiskMountInfo, FolderUsage};
use crate::monitors::scan_directory_children;
use crate::settings::Language;
use crate::ui::helpers::clear_box;
use crate::ui::icons::{self, icon_label, icon_title};

struct FsRowWidgets {
    mount_point: String,
    right_lbl: Label,
    bar: ProgressBar,
}

type DuCache = Rc<RefCell<HashMap<PathBuf, Vec<FolderUsage>>>>;

pub struct StorageTab {
    pub root: ScrolledWindow,
    fs_container: GtkBox,
    disk_io_container: GtkBox,
    fs_rows: RefCell<Vec<FsRowWidgets>>,
    du_cache: DuCache,
}

impl StorageTab {
    pub fn new(lang: Language) -> Self {
        let s = tr(lang);
        let storage_root = GtkBox::new(Orientation::Vertical, 18);
        storage_root.set_vexpand(true);
        storage_root.set_margin_top(20);
        storage_root.set_margin_bottom(20);
        storage_root.set_margin_start(20);
        storage_root.set_margin_end(20);

        let fs_card = GtkBox::new(Orientation::Vertical, 12);
        fs_card.add_css_class("card");
        fs_card.set_vexpand(true);
        fs_card.append(&icon_title(icons::HARD_DRIVE, s.mounted_fs_title));
        let fs_container = GtkBox::new(Orientation::Vertical, 14);
        fs_card.append(&fs_container);
        storage_root.append(&fs_card);

        let disk_io_card = GtkBox::new(Orientation::Vertical, 12);
        disk_io_card.add_css_class("card");
        disk_io_card.append(&icon_title(icons::PULSE, s.disk_io_title));
        let disk_io_container = GtkBox::new(Orientation::Vertical, 10);
        disk_io_card.append(&disk_io_container);
        storage_root.append(&disk_io_card);

        let root = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&storage_root)
            .build();

        Self {
            root,
            fs_container,
            disk_io_container,
            fs_rows: RefCell::new(Vec::new()),
            du_cache: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    pub fn update(&self, disks: &[DiskMountInfo], io_list: &[DiskIoStats]) {
        self.update_filesystems(disks);
        render_disk_io(&self.disk_io_container, io_list);
    }

    fn update_filesystems(&self, disks: &[DiskMountInfo]) {
        let same_mounts = {
            let rows = self.fs_rows.borrow();
            rows.len() == disks.len()
                && rows
                    .iter()
                    .zip(disks.iter())
                    .all(|(r, d)| r.mount_point == d.mount_point)
        };

        if same_mounts && !disks.is_empty() {
            let rows = self.fs_rows.borrow();
            for (r, d) in rows.iter().zip(disks.iter()) {
                let pct = d.used_percent();
                r.right_lbl.set_label(&format!(
                    "{} / {} ({:.1}% • {} free)",
                    format_bytes(d.used_bytes),
                    format_bytes(d.total_bytes),
                    pct,
                    format_bytes(d.available_bytes)
                ));
                update_disk_bar(&r.bar, pct);
            }
            return;
        }

        clear_box(&self.fs_container);
        let mut new_rows = Vec::with_capacity(disks.len());

        if disks.is_empty() {
            self.fs_container.append(
                &Label::builder()
                    .label("No mounted block devices found.")
                    .halign(Align::Start)
                    .build(),
            );
            *self.fs_rows.borrow_mut() = new_rows;
            return;
        }

        for d in disks {
            let row = GtkBox::new(Orientation::Vertical, 6);
            let top = GtkBox::new(Orientation::Horizontal, 8);

            let expand_btn = ToggleButton::builder()
                .label(icons::ARROW_RIGHT)
                .tooltip_text("Show folder sizes")
                .css_classes(["tree-toggle", "ri-icon"])
                .build();

            let left = Label::builder()
                .label(&format!("{} ({} • {})", d.mount_point, d.device, d.fs_type))
                .halign(Align::Start)
                .hexpand(true)
                .css_classes(["mono"])
                .build();

            let pct = d.used_percent();
            let right_lbl = Label::builder()
                .label(&format!(
                    "{} / {} ({:.1}% • {} free)",
                    format_bytes(d.used_bytes),
                    format_bytes(d.total_bytes),
                    pct,
                    format_bytes(d.available_bytes)
                ))
                .halign(Align::End)
                .css_classes(["metric-sub", "mono"])
                .build();

            top.append(&expand_btn);
            top.append(&left);
            top.append(&right_lbl);

            let bar = ProgressBar::new();
            update_disk_bar(&bar, pct);

            let children_box = GtkBox::new(Orientation::Vertical, 6);
            children_box.set_margin_start(28);
            children_box.set_margin_top(4);
            children_box.set_visible(false);

            wire_expand_button(
                &expand_btn,
                PathBuf::from(&d.mount_point),
                d.used_bytes.max(1),
                &children_box,
                &self.du_cache,
            );

            row.append(&top);
            row.append(&bar);
            row.append(&children_box);
            self.fs_container.append(&row);

            new_rows.push(FsRowWidgets {
                mount_point: d.mount_point.clone(),
                right_lbl,
                bar,
            });
        }

        *self.fs_rows.borrow_mut() = new_rows;
    }
}

fn wire_expand_button(
    btn: &ToggleButton,
    dir_path: PathBuf,
    parent_bytes: u64,
    children_box: &GtkBox,
    cache: &DuCache,
) {
    let children_box = children_box.clone();
    let cache = cache.clone();
    btn.connect_toggled(move |b| {
        if !b.is_active() {
            b.set_label(icons::ARROW_RIGHT);
            children_box.set_visible(false);
            return;
        }

        b.set_label(icons::ARROW_DOWN);
        children_box.set_visible(true);

        if let Some(items) = cache.borrow().get(&dir_path).cloned() {
            populate_folder_children(&children_box, &items, parent_bytes, &cache);
            return;
        }

        clear_box(&children_box);
        children_box.append(
            &Label::builder()
                .label(&format!("Scanning {}...", dir_path.display()))
                .halign(Align::Start)
                .css_classes(["metric-sub", "mono"])
                .build(),
        );

        let (tx, rx) = std::sync::mpsc::channel::<Vec<FolderUsage>>();
        let scan_path = dir_path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(scan_directory_children(&scan_path));
        });

        let children_box_cb = children_box.clone();
        let cache_cb = cache.clone();
        let dir_key = dir_path.clone();
        let btn_cb = b.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            match rx.try_recv() {
                Ok(items) => {
                    cache_cb.borrow_mut().insert(dir_key.clone(), items.clone());
                    if btn_cb.is_active() {
                        populate_folder_children(&children_box_cb, &items, parent_bytes, &cache_cb);
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        });
    });
}

fn populate_folder_children(
    container: &GtkBox,
    items: &[FolderUsage],
    parent_bytes: u64,
    cache: &DuCache,
) {
    clear_box(container);
    if items.is_empty() {
        container.append(
            &Label::builder()
                .label("(empty or no readable entries)")
                .halign(Align::Start)
                .css_classes(["metric-sub", "mono"])
                .build(),
        );
        return;
    }

    let total_sum: u64 = items.iter().map(|i| i.bytes).sum::<u64>().max(parent_bytes).max(1);

    for item in items.iter().take(40) {
        let entry_box = GtkBox::new(Orientation::Vertical, 4);
        let row = GtkBox::new(Orientation::Horizontal, 8);

        let sub_children = GtkBox::new(Orientation::Vertical, 6);
        sub_children.set_margin_start(26);
        sub_children.set_visible(false);

        if item.is_dir {
            let sub_btn = ToggleButton::builder()
                .label(icons::ARROW_RIGHT)
                .css_classes(["tree-toggle", "ri-icon"])
                .build();
            wire_expand_button(
                &sub_btn,
                item.path.clone(),
                item.bytes.max(1),
                &sub_children,
                cache,
            );
            row.append(&sub_btn);
            row.append(&icon_label(icons::FOLDER));
        } else {
            row.append(&icon_label(icons::FILE));
        }

        let name_text = if item.is_dir {
            format!("{}/", item.name)
        } else {
            item.name.clone()
        };
        let name_lbl = Label::builder()
            .label(&name_text)
            .halign(Align::Start)
            .hexpand(true)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["mono"])
            .build();

        let pct = (item.bytes as f64 / total_sum as f64) * 100.0;
        let size_lbl = Label::builder()
            .label(&format!("{} ({:.1}%)", format_bytes(item.bytes), pct))
            .halign(Align::End)
            .css_classes(["metric-sub", "mono"])
            .build();

        let mini_bar = ProgressBar::new();
        mini_bar.set_fraction((pct / 100.0).clamp(0.0, 1.0));
        mini_bar.add_css_class("bar-disk");

        row.append(&name_lbl);
        row.append(&size_lbl);
        entry_box.append(&row);
        entry_box.append(&mini_bar);
        if item.is_dir {
            entry_box.append(&sub_children);
        }
        container.append(&entry_box);
    }
}

fn update_disk_bar(bar: &ProgressBar, pct: f64) {
    bar.remove_css_class("bar-disk");
    bar.remove_css_class("bar-warn");
    bar.remove_css_class("bar-crit");
    bar.set_fraction((pct / 100.0).clamp(0.0, 1.0));
    if pct >= 90.0 {
        bar.add_css_class("bar-crit");
    } else if pct >= 75.0 {
        bar.add_css_class("bar-warn");
    } else {
        bar.add_css_class("bar-disk");
    }
}

fn render_disk_io(container: &GtkBox, io_list: &[DiskIoStats]) {
    clear_box(container);
    if io_list.is_empty() {
        container.append(
            &Label::builder()
                .label("No block devices found.")
                .halign(Align::Start)
                .build(),
        );
        return;
    }
    for io in io_list {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        let name = Label::builder()
            .label(&io.device)
            .hexpand(true)
            .halign(Align::Start)
            .css_classes(["mono"])
            .build();
        let stats = Label::builder()
            .label(&format!(
                "R: {}  W: {}",
                format_rate(io.read_bytes_per_sec),
                format_rate(io.write_bytes_per_sec)
            ))
            .halign(Align::End)
            .css_classes(["metric-sub", "mono"])
            .build();
        row.append(&name);
        row.append(&stats);
        container.append(&row);
    }
}
