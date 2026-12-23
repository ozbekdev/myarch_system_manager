use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, FlowBox, Label, Orientation, ProgressBar, ScrolledWindow, SelectionMode,
};

use crate::i18n::tr;
use crate::models::{format_bytes, format_rate, format_uptime, SystemInfo, SystemSnapshot};
use crate::settings::Language;
use crate::ui::charts::HistoryChart;
use crate::ui::helpers::apply_usage_class;
use crate::ui::icons::{self, icon_title};

struct CoreWidgets {
    index: usize,
    label: Label,
    bar: ProgressBar,
}

pub struct OverviewTab {
    pub root: ScrolledWindow,
    cpu_pct_lbl: Label,
    cpu_bar: ProgressBar,
    load_lbl: Label,
    mem_pct_lbl: Label,
    mem_bar: ProgressBar,
    mem_sub_lbl: Label,
    swap_sub_lbl: Label,
    uptime_lbl: Label,
    net_summary_lbl: Label,
    thermal_lbl: Label,
    cpu_mem_chart: HistoryChart,
    net_chart: HistoryChart,
    core_widgets: Vec<CoreWidgets>,
    lang: Language,
}

impl OverviewTab {
    pub fn new(sys_info: &SystemInfo, lang: Language, dark_mode: bool) -> Self {
        let s = tr(lang);
        let overview_root = GtkBox::new(Orientation::Vertical, 14);
        overview_root.set_vexpand(true);
        overview_root.set_margin_top(14);
        overview_root.set_margin_bottom(14);
        overview_root.set_margin_start(16);
        overview_root.set_margin_end(16);

        let cards_row = GtkBox::new(Orientation::Horizontal, 14);
        cards_row.set_homogeneous(true);

        // CPU Card
        let cpu_card = GtkBox::new(Orientation::Vertical, 8);
        cpu_card.add_css_class("card");
        cpu_card.append(&icon_title(icons::CPU, s.cpu_title));
        let cpu_pct_lbl = Label::builder()
            .label("0.0%")
            .halign(Align::Start)
            .css_classes(["metric-big"])
            .build();
        let cpu_bar = ProgressBar::new();
        let cpu_sub_lbl = Label::builder()
            .label(&format!("{} ({} {})", sys_info.cpu_model, sys_info.core_count, s.cores_word))
            .halign(Align::Start)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["metric-sub"])
            .build();
        let load_lbl = Label::builder()
            .label(&format!("{}: 0.00, 0.00, 0.00", s.load_word))
            .halign(Align::Start)
            .css_classes(["metric-sub", "mono"])
            .build();
        cpu_card.append(&cpu_pct_lbl);
        cpu_card.append(&cpu_bar);
        cpu_card.append(&cpu_sub_lbl);
        cpu_card.append(&load_lbl);

        // Memory Card
        let mem_card = GtkBox::new(Orientation::Vertical, 8);
        mem_card.add_css_class("card");
        mem_card.append(&icon_title(icons::MEMORY, s.memory_title));
        let mem_pct_lbl = Label::builder()
            .label("0.0%")
            .halign(Align::Start)
            .css_classes(["metric-big"])
            .build();
        let mem_bar = ProgressBar::new();
        mem_bar.add_css_class("bar-mem");
        let mem_sub_lbl = Label::builder()
            .label("0.0 GB / 0.0 GB")
            .halign(Align::Start)
            .css_classes(["metric-sub", "mono"])
            .build();
        let swap_sub_lbl = Label::builder()
            .label("Swap: 0.0 GB / 0.0 GB")
            .halign(Align::Start)
            .css_classes(["metric-sub", "mono"])
            .build();
        mem_card.append(&mem_pct_lbl);
        mem_card.append(&mem_bar);
        mem_card.append(&mem_sub_lbl);
        mem_card.append(&swap_sub_lbl);

        // System & Thermals Card
        let sys_card = GtkBox::new(Orientation::Vertical, 6);
        sys_card.add_css_class("card");
        sys_card.append(&icon_title(icons::PULSE, s.system_title));
        let os_lbl = Label::builder()
            .label(&format!("{} ({})", sys_info.os_name, sys_info.architecture))
            .halign(Align::Start)
            .ellipsize(gtk4::pango::EllipsizeMode::End)
            .css_classes(["metric-sub"])
            .build();
        let uptime_lbl = Label::builder()
            .label(&format!("{}: 0m 0s", s.uptime_word))
            .halign(Align::Start)
            .css_classes(["metric-sub", "mono"])
            .build();
        let net_summary_lbl = Label::builder()
            .label("Net: ↓ 0 B/s  ↑ 0 B/s")
            .halign(Align::Start)
            .css_classes(["metric-sub", "mono"])
            .build();
        let thermal_lbl = Label::builder()
            .label("Sensors: reading...")
            .halign(Align::Start)
            .wrap(true)
            .css_classes(["metric-sub", "mono"])
            .build();
        sys_card.append(&os_lbl);
        sys_card.append(&uptime_lbl);
        sys_card.append(&net_summary_lbl);
        sys_card.append(&thermal_lbl);

        cards_row.append(&cpu_card);
        cards_row.append(&mem_card);
        cards_row.append(&sys_card);
        overview_root.append(&cards_row);

        // Charts row (expands to fill vertical window space)
        let charts_row = GtkBox::new(Orientation::Horizontal, 18);
        charts_row.set_homogeneous(true);
        charts_row.set_vexpand(true);

        let cpu_chart_card = GtkBox::new(Orientation::Vertical, 6);
        cpu_chart_card.add_css_class("card");
        cpu_chart_card.set_vexpand(true);
        cpu_chart_card.append(&icon_title(icons::LINE_CHART, s.cpu_mem_history));
        let cpu_mem_chart = HistoryChart::new(
            60,
            Some(100.0),
            "%",
            vec![
                ("CPU", (0.23, 0.51, 0.96)),
                ("RAM", (0.66, 0.33, 0.97)),
            ],
        );
        cpu_mem_chart.set_dark_mode(dark_mode);
        cpu_chart_card.append(&cpu_mem_chart.widget);

        let net_chart_card = GtkBox::new(Orientation::Vertical, 6);
        net_chart_card.add_css_class("card");
        net_chart_card.set_vexpand(true);
        net_chart_card.append(&icon_title(icons::GLOBAL, s.net_throughput));
        let net_chart = HistoryChart::new(
            60,
            None,
            "",
            vec![
                (s.download_word, (0.06, 0.73, 0.51)),
                (s.upload_word, (0.96, 0.62, 0.04)),
            ],
        );
        net_chart.set_dark_mode(dark_mode);
        net_chart_card.append(&net_chart.widget);

        charts_row.append(&cpu_chart_card);
        charts_row.append(&net_chart_card);
        overview_root.append(&charts_row);

        // Per-core CPU section
        let cores_card = GtkBox::new(Orientation::Vertical, 8);
        cores_card.add_css_class("card");
        cores_card.append(&icon_title(icons::APPS, s.per_core_cpu));
        let cores_flow = FlowBox::builder()
            .valign(Align::Start)
            .max_children_per_line(4)
            .min_children_per_line(2)
            .row_spacing(12)
            .column_spacing(12)
            .homogeneous(true)
            .selection_mode(SelectionMode::None)
            .build();

        let mut core_widgets = Vec::with_capacity(sys_info.core_count);
        for index in 0..sys_info.core_count {
            let cbox = GtkBox::new(Orientation::Vertical, 8);
            cbox.add_css_class("core-box");
            let label = Label::builder()
                .label(&format!("{} {}: 0%", s.core_word, index))
                .halign(Align::Start)
                .css_classes(["core-label"])
                .build();
            let bar = ProgressBar::new();
            cbox.append(&label);
            cbox.append(&bar);
            cores_flow.insert(&cbox, -1);
            core_widgets.push(CoreWidgets { index, label, bar });
        }
        cores_card.append(&cores_flow);
        overview_root.append(&cores_card);

        let root = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&overview_root)
            .build();

        Self {
            root,
            cpu_pct_lbl,
            cpu_bar,
            load_lbl,
            mem_pct_lbl,
            mem_bar,
            mem_sub_lbl,
            swap_sub_lbl,
            uptime_lbl,
            net_summary_lbl,
            thermal_lbl,
            cpu_mem_chart,
            net_chart,
            core_widgets,
            lang,
        }
    }

    pub fn set_dark_mode(&self, dark: bool) {
        self.cpu_mem_chart.set_dark_mode(dark);
        self.net_chart.set_dark_mode(dark);
    }

    pub fn update(&self, snap: &SystemSnapshot) {
        let s = tr(self.lang);
        self.cpu_pct_lbl
            .set_label(&format!("{:.1}%", snap.cpu.total_percent));
        self.cpu_bar
            .set_fraction((snap.cpu.total_percent / 100.0).clamp(0.0, 1.0));
        apply_usage_class(&self.cpu_bar, snap.cpu.total_percent, false);
        self.load_lbl.set_label(&format!(
            "{}: {:.2}, {:.2}, {:.2}",
            s.load_word, snap.load_avg.0, snap.load_avg.1, snap.load_avg.2
        ));

        let mem_pct = snap.memory.used_percent();
        self.mem_pct_lbl.set_label(&format!("{:.1}%", mem_pct));
        self.mem_bar.set_fraction((mem_pct / 100.0).clamp(0.0, 1.0));
        apply_usage_class(&self.mem_bar, mem_pct, true);
        self.mem_sub_lbl.set_label(&format!(
            "{} / {} (Avail: {}, Cached: {})",
            format_bytes(snap.memory.used_kb * 1024),
            format_bytes(snap.memory.total_kb * 1024),
            format_bytes(snap.memory.available_kb * 1024),
            format_bytes(snap.memory.cached_kb * 1024),
        ));
        self.swap_sub_lbl.set_label(&format!(
            "Swap: {} / {} ({:.0}%)",
            format_bytes(snap.memory.swap_used_kb * 1024),
            format_bytes(snap.memory.swap_total_kb * 1024),
            snap.memory.swap_percent()
        ));

        self.uptime_lbl
            .set_label(&format!("{}: {}", s.uptime_word, format_uptime(snap.uptime_secs)));
        self.net_summary_lbl.set_label(&format!(
            "Net: ↓ {}  ↑ {}",
            format_rate(snap.total_rx_per_sec),
            format_rate(snap.total_tx_per_sec)
        ));

        if snap.thermals.is_empty() {
            self.thermal_lbl
                .set_label("Sensors: no thermal zones exposed");
        } else {
            let summary: Vec<String> = snap
                .thermals
                .iter()
                .take(4)
                .map(|t| format!("{}: {:.1}°C", t.label, t.temp_celsius))
                .collect();
            self.thermal_lbl.set_label(&summary.join(" • "));
        }

        self.cpu_mem_chart
            .push_values(&[snap.cpu.total_percent, mem_pct]);
        self.net_chart
            .push_values(&[snap.total_rx_per_sec, snap.total_tx_per_sec]);

        for (cw, &pct) in self
            .core_widgets
            .iter()
            .zip(snap.cpu.per_core_percent.iter())
        {
            cw.label.set_label(&format!("{} {}: {:.0}%", s.core_word, cw.index, pct));
            cw.bar.set_fraction((pct / 100.0).clamp(0.0, 1.0));
            apply_usage_class(&cw.bar, pct, false);
        }
    }
}
