use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::DrawingArea;

#[derive(Clone)]
pub struct ChartSeries {
    pub data: VecDeque<f64>,
    pub color: (f64, f64, f64),
    pub label: String,
}

pub struct ChartState {
    pub capacity: usize,
    pub fixed_max: Option<f64>,
    pub series: Vec<ChartSeries>,
    pub unit_suffix: String,
    pub dark_mode: bool,
}

#[derive(Clone)]
pub struct HistoryChart {
    pub widget: DrawingArea,
    state: Rc<RefCell<ChartState>>,
}

impl HistoryChart {
    pub fn new(
        capacity: usize,
        fixed_max: Option<f64>,
        unit_suffix: &str,
        series_defs: Vec<(&str, (f64, f64, f64))>,
    ) -> Self {
        let series = series_defs
            .into_iter()
            .map(|(label, color)| {
                let mut data = VecDeque::with_capacity(capacity);
                data.resize(capacity, 0.0);
                ChartSeries {
                    data,
                    color,
                    label: label.to_string(),
                }
            })
            .collect();

        let state = Rc::new(RefCell::new(ChartState {
            capacity,
            fixed_max,
            series,
            unit_suffix: unit_suffix.to_string(),
            dark_mode: true,
        }));

        let area = DrawingArea::builder()
            .hexpand(true)
            .vexpand(true)
            .content_height(160)
            .build();

        let state_clone = state.clone();
        area.set_draw_func(move |_area, cr, width, height| {
            let st = state_clone.borrow();
            draw_chart(cr, width as f64, height as f64, &st);
        });

        Self {
            widget: area,
            state,
        }
    }

    pub fn set_dark_mode(&self, dark: bool) {
        self.state.borrow_mut().dark_mode = dark;
        self.widget.queue_draw();
    }

    pub fn push_values(&self, values: &[f64]) {
        {
            let mut st = self.state.borrow_mut();
            let cap = st.capacity;
            for (i, s) in st.series.iter_mut().enumerate() {
                let v = values.get(i).copied().unwrap_or(0.0);
                if s.data.len() >= cap {
                    s.data.pop_front();
                }
                s.data.push_back(v);
            }
        }
        self.widget.queue_draw();
    }
}

fn draw_chart(cr: &cairo::Context, w: f64, h: f64, st: &ChartState) {
    if w <= 10.0 || h <= 10.0 {
        return;
    }

    let pad_left = 64.0;
    let pad_right = 16.0;
    let pad_top = 18.0;
    let pad_bottom = 30.0;

    let plot_w = (w - pad_left - pad_right).max(1.0);
    let plot_h = (h - pad_top - pad_bottom).max(1.0);

    if st.dark_mode {
        cr.set_source_rgba(0.09, 0.11, 0.15, 0.92);
    } else {
        cr.set_source_rgba(0.95, 0.97, 0.99, 0.98);
    }
    rounded_rect(cr, 0.0, 0.0, w, h, 12.0);
    let _ = cr.fill();

    let max_val = match st.fixed_max {
        Some(m) => m,
        None => {
            let peak = st
                .series
                .iter()
                .flat_map(|s| s.data.iter().copied())
                .fold(0.0_f64, f64::max);
            (peak * 1.2).max(1024.0)
        }
    };

    cr.select_font_face(
        "Space Grotesk",
        cairo::FontSlant::Normal,
        cairo::FontWeight::Normal,
    );
    cr.set_line_width(1.0);
    cr.set_font_size(12.5);
    for step in 0..=4 {
        let frac = step as f64 / 4.0;
        let y = pad_top + plot_h * (1.0 - frac);

        if st.dark_mode {
            cr.set_source_rgba(1.0, 1.0, 1.0, if step == 0 { 0.18 } else { 0.09 });
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, if step == 0 { 0.18 } else { 0.08 });
        }
        cr.move_to(pad_left, y);
        cr.line_to(pad_left + plot_w, y);
        let _ = cr.stroke();

        let label_val = max_val * frac;
        let label_text = if st.fixed_max.is_some() {
            format!("{:.0}{}", label_val, st.unit_suffix)
        } else {
            format_short_rate(label_val)
        };
        if st.dark_mode {
            cr.set_source_rgba(0.84, 0.88, 0.94, 0.95);
        } else {
            cr.set_source_rgba(0.20, 0.25, 0.33, 0.95);
        }
        cr.move_to(8.0, y + 4.5);
        let _ = cr.show_text(&label_text);
    }

    cr.save().ok();
    cr.rectangle(pad_left, pad_top, plot_w, plot_h);
    cr.clip();

    for series in &st.series {
        let len = series.data.len();
        if len < 2 {
            continue;
        }
        let (r, g, b) = series.color;

        let grad = cairo::LinearGradient::new(0.0, pad_top, 0.0, pad_top + plot_h);
        grad.add_color_stop_rgba(0.0, r, g, b, 0.35);
        grad.add_color_stop_rgba(1.0, r, g, b, 0.02);

        let dx = plot_w / (len - 1) as f64;
        cr.new_path();
        for (idx, &val) in series.data.iter().enumerate() {
            let x = pad_left + idx as f64 * dx;
            let norm = (val / max_val).clamp(0.0, 1.0);
            let y = pad_top + plot_h * (1.0 - norm);
            if idx == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        cr.line_to(pad_left + plot_w, pad_top + plot_h);
        cr.line_to(pad_left, pad_top + plot_h);
        cr.close_path();
        let _ = cr.set_source(&grad);
        let _ = cr.fill();

        cr.new_path();
        for (idx, &val) in series.data.iter().enumerate() {
            let x = pad_left + idx as f64 * dx;
            let norm = (val / max_val).clamp(0.0, 1.0);
            let y = pad_top + plot_h * (1.0 - norm);
            if idx == 0 {
                cr.move_to(x, y);
            } else {
                cr.line_to(x, y);
            }
        }
        cr.set_source_rgba(r, g, b, 1.0);
        cr.set_line_width(2.5);
        let _ = cr.stroke();
    }

    cr.restore().ok();

    let mut lx = pad_left + 8.0;
    let ly = h - 8.0;
    cr.set_font_size(13.5);
    for series in &st.series {
        let (r, g, b) = series.color;
        cr.set_source_rgba(r, g, b, 1.0);
        cr.rectangle(lx, ly - 10.0, 12.0, 10.0);
        let _ = cr.fill();

        if st.dark_mode {
            cr.set_source_rgba(0.92, 0.95, 0.98, 0.98);
        } else {
            cr.set_source_rgba(0.08, 0.12, 0.20, 0.98);
        }
        cr.move_to(lx + 18.0, ly);
        let latest = series.data.back().copied().unwrap_or(0.0);
        let text = if st.fixed_max.is_some() {
            format!("{}: {:.1}{}", series.label, latest, st.unit_suffix)
        } else {
            format!("{}: {}", series.label, format_short_rate(latest))
        };
        let _ = cr.show_text(&text);
        lx += 185.0;
    }
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let d = std::f64::consts::PI / 180.0;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -90.0 * d, 0.0 * d);
    cr.arc(x + w - r, y + h - r, r, 0.0 * d, 90.0 * d);
    cr.arc(x + r, y + h - r, r, 90.0 * d, 180.0 * d);
    cr.arc(x + r, y + r, r, 180.0 * d, 270.0 * d);
    cr.close_path();
}

fn format_short_rate(bps: f64) -> String {
    if bps >= 1024.0 * 1024.0 {
        format!("{:.1}M/s", bps / (1024.0 * 1024.0))
    } else if bps >= 1024.0 {
        format!("{:.0}K/s", bps / 1024.0)
    } else {
        format!("{:.0}B/s", bps)
    }
}
