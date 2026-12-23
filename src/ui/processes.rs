use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Label, ListBox, ListBoxRow, Orientation,
    ScrolledWindow, SearchEntry, SelectionMode,
};

use crate::i18n::tr;
use crate::models::{format_bytes, ProcessInfo};
use crate::monitors::send_signal;
use crate::settings::Language;
use crate::ui::icons::{self, icon_button_content};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortField {
    Cpu,
    Memory,
    Pid,
    Name,
}

pub struct ProcessesTab {
    pub root: ScrolledWindow,
    proc_list: ListBox,
    search_entry: SearchEntry,
    sort_dropdown: DropDown,
    proc_count_lbl: Label,
    selected_pid: Rc<RefCell<Option<u32>>>,
    last_processes: Rc<RefCell<Vec<ProcessInfo>>>,
}

impl ProcessesTab {
    pub fn new(lang: Language) -> Self {
        let s = tr(lang);
        let root = GtkBox::new(Orientation::Vertical, 12);
        root.set_vexpand(true);
        root.set_margin_top(16);
        root.set_margin_bottom(16);
        root.set_margin_start(18);
        root.set_margin_end(18);

        let toolbar = GtkBox::new(Orientation::Horizontal, 10);
        let search_entry = SearchEntry::builder()
            .placeholder_text(s.search_proc_ph)
            .hexpand(true)
            .build();
        let sort_dropdown =
            DropDown::from_strings(&["CPU %", "Memory", "PID", "Name"]);
        let proc_count_lbl = Label::builder()
            .label("0")
            .css_classes(["metric-sub", "mono"])
            .build();

        let term_btn = Button::builder()
            .child(&icon_button_content(icons::STOP_CIRCLE, s.terminate))
            .tooltip_text("SIGTERM")
            .css_classes(["warning-action"])
            .sensitive(false)
            .build();
        let kill_btn = Button::builder()
            .child(&icon_button_content(icons::CLOSE_CIRCLE, s.force_kill))
            .tooltip_text("SIGKILL")
            .css_classes(["destructive-action"])
            .sensitive(false)
            .build();

        toolbar.append(&search_entry);
        toolbar.append(&sort_dropdown);
        toolbar.append(&proc_count_lbl);
        toolbar.append(&term_btn);
        toolbar.append(&kill_btn);
        root.append(&toolbar);

        let status_lbl = Label::builder()
            .label(s.select_proc_hint)
            .halign(Align::Start)
            .css_classes(["metric-sub"])
            .build();
        root.append(&status_lbl);

        let table_card = GtkBox::new(Orientation::Vertical, 0);
        table_card.add_css_class("card");
        table_card.set_vexpand(true);

        let header_row = make_proc_row(
            s.col_pid,
            s.col_process,
            s.col_state,
            s.col_threads,
            s.col_cpu,
            s.col_memory,
            s.col_command,
        );
        header_row.add_css_class("proc-header");
        table_card.append(&header_row);

        let proc_list = ListBox::builder()
            .selection_mode(SelectionMode::Single)
            .css_classes(["proc-list"])
            .build();
        let proc_scroll = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&proc_list)
            .build();
        table_card.append(&proc_scroll);
        root.append(&table_card);

        let selected_pid: Rc<RefCell<Option<u32>>> = Rc::new(RefCell::new(None));
        let last_processes: Rc<RefCell<Vec<ProcessInfo>>> = Rc::new(RefCell::new(Vec::new()));

        {
            let selected_pid = selected_pid.clone();
            let term_btn = term_btn.clone();
            let kill_btn = kill_btn.clone();
            proc_list.connect_row_selected(move |_, row_opt| {
                let pid_opt = row_opt.and_then(|r| r.widget_name().parse::<u32>().ok());
                *selected_pid.borrow_mut() = pid_opt;
                let has_sel = pid_opt.is_some();
                term_btn.set_sensitive(has_sel);
                kill_btn.set_sensitive(has_sel);
            });
        }

        {
            let selected_pid = selected_pid.clone();
            let status_lbl = status_lbl.clone();
            term_btn.connect_clicked(move |_| {
                if let Some(pid) = *selected_pid.borrow() {
                    match send_signal(pid, libc::SIGTERM) {
                        Ok(()) => status_lbl.set_label(&format!("Sent SIGTERM to PID {}.", pid)),
                        Err(e) => {
                            status_lbl.set_label(&format!("Failed to terminate PID {}: {}", pid, e))
                        }
                    }
                }
            });
        }
        {
            let selected_pid = selected_pid.clone();
            let status_lbl = status_lbl.clone();
            kill_btn.connect_clicked(move |_| {
                if let Some(pid) = *selected_pid.borrow() {
                    match send_signal(pid, libc::SIGKILL) {
                        Ok(()) => status_lbl.set_label(&format!("Sent SIGKILL to PID {}.", pid)),
                        Err(e) => {
                            status_lbl.set_label(&format!("Failed to kill PID {}: {}", pid, e))
                        }
                    }
                }
            });
        }

        {
            let last_processes = last_processes.clone();
            let proc_list = proc_list.clone();
            let sort_dropdown = sort_dropdown.clone();
            let proc_count_lbl = proc_count_lbl.clone();
            let selected_pid = selected_pid.clone();
            search_entry.connect_search_changed(move |entry| {
                let procs = last_processes.borrow();
                render_process_list(
                    &proc_list,
                    &procs,
                    &entry.text(),
                    dropdown_to_sort(&sort_dropdown),
                    &proc_count_lbl,
                    &selected_pid,
                );
            });
        }
        {
            let last_processes = last_processes.clone();
            let proc_list = proc_list.clone();
            let search_entry = search_entry.clone();
            let proc_count_lbl = proc_count_lbl.clone();
            let selected_pid = selected_pid.clone();
            sort_dropdown.connect_selected_notify(move |dd| {
                let procs = last_processes.borrow();
                render_process_list(
                    &proc_list,
                    &procs,
                    &search_entry.text(),
                    dropdown_to_sort(dd),
                    &proc_count_lbl,
                    &selected_pid,
                );
            });
        }

        let root = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&root)
            .build();

        Self {
            root,
            proc_list,
            search_entry,
            sort_dropdown,
            proc_count_lbl,
            selected_pid,
            last_processes,
        }
    }

    pub fn update(&self, processes: Vec<ProcessInfo>) {
        *self.last_processes.borrow_mut() = processes;
        let procs = self.last_processes.borrow();
        render_process_list(
            &self.proc_list,
            &procs,
            &self.search_entry.text(),
            dropdown_to_sort(&self.sort_dropdown),
            &self.proc_count_lbl,
            &self.selected_pid,
        );
    }
}

fn dropdown_to_sort(dd: &DropDown) -> SortField {
    match dd.selected() {
        1 => SortField::Memory,
        2 => SortField::Pid,
        3 => SortField::Name,
        _ => SortField::Cpu,
    }
}

fn make_proc_row(
    pid: &str,
    name: &str,
    state: &str,
    threads: &str,
    cpu: &str,
    mem: &str,
    cmd: &str,
) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 10);
    row.append(&Label::builder().label(pid).width_chars(7).xalign(0.0).css_classes(["mono"]).build());
    row.append(
        &Label::builder()
            .label(name)
            .width_chars(18)
            .max_width_chars(18)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .build(),
    );
    row.append(&Label::builder().label(state).width_chars(6).xalign(0.5).css_classes(["mono"]).build());
    row.append(&Label::builder().label(threads).width_chars(8).xalign(1.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(cpu).width_chars(8).xalign(1.0).css_classes(["mono"]).build());
    row.append(&Label::builder().label(mem).width_chars(10).xalign(1.0).css_classes(["mono"]).build());
    row.append(
        &Label::builder()
            .label(cmd)
            .hexpand(true)
            .xalign(0.0)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["metric-sub", "mono"])
            .build(),
    );
    row
}

fn render_process_list(
    list: &ListBox,
    procs: &[ProcessInfo],
    query: &str,
    sort: SortField,
    count_lbl: &Label,
    selected_pid: &Rc<RefCell<Option<u32>>>,
) {
    let q = query.trim().to_lowercase();
    let mut filtered: Vec<&ProcessInfo> = procs
        .iter()
        .filter(|p| {
            q.is_empty()
                || p.name.to_lowercase().contains(&q)
                || p.cmdline.to_lowercase().contains(&q)
                || p.pid.to_string().contains(&q)
        })
        .collect();

    match sort {
        SortField::Cpu => filtered.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.memory_kb.cmp(&a.memory_kb))
        }),
        SortField::Memory => filtered.sort_by(|a, b| b.memory_kb.cmp(&a.memory_kb)),
        SortField::Pid => filtered.sort_by(|a, b| a.pid.cmp(&b.pid)),
        SortField::Name => filtered.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
    }

    count_lbl.set_label(&format!("{} / {} processes", filtered.len(), procs.len()));
    let prev_sel = *selected_pid.borrow();

    while let Some(child) = list.first_child() {
        list.remove(&child);
    }

    let mut row_to_select: Option<ListBoxRow> = None;
    for p in filtered.into_iter().take(150) {
        let row_box = make_proc_row(
            &p.pid.to_string(),
            &p.name,
            &p.state.to_string(),
            &p.threads.to_string(),
            &format!("{:.1}%", p.cpu_percent),
            &format_bytes(p.memory_kb * 1024),
            &p.cmdline,
        );
        let row = ListBoxRow::builder().child(&row_box).build();
        row.set_widget_name(&p.pid.to_string());
        if prev_sel == Some(p.pid) {
            row_to_select = Some(row.clone());
        }
        list.append(&row);
    }

    if let Some(row) = row_to_select {
        list.select_row(Some(&row));
    }
}
