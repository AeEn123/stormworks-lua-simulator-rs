use eframe::egui::{self, Color32, Sense, Vec2};

use super::{AppState, Tab};
use crate::live::{LiveMode, bridge_script};
use crate::locale::{tr, tr_args};
use crate::screen::MONITOR_SIZES;
use crate::sim::touch::{TOUCH_BOOL_CHANNELS, TOUCH_NUMBER_CHANNELS};
use crate::sim::{CHANNEL_COUNT, LogLevel, PropValue};

pub(crate) struct Viewer<'a> {
    pub app: &'a mut AppState,
}

impl egui_dock::TabViewer for Viewer<'_> {
    type Tab = Tab;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        match tab {
            Tab::Screen => tr("tab-screen"),
            Tab::Inputs => tr("tab-inputs"),
            Tab::Outputs => tr("tab-outputs"),
            Tab::Properties => tr("tab-properties"),
            Tab::Console => tr("tab-console"),
            Tab::Live => tr("tab-live"),
        }
        .into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            Tab::Screen => screen_tab(self.app, ui),
            Tab::Inputs => inputs_tab(self.app, ui),
            Tab::Outputs => outputs_tab(self.app, ui),
            Tab::Properties => properties_tab(self.app, ui),
            Tab::Console => console_tab(self.app, ui),
            Tab::Live => live_tab(self.app, ui),
        }
    }
}

fn screen_tab(app: &mut AppState, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(tr("screen-monitor"));
        egui::ComboBox::from_id_salt("monitor-size")
            .selected_text(app.monitor.to_string())
            .show_ui(ui, |ui| {
                for size in MONITOR_SIZES {
                    ui.selectable_value(&mut app.monitor, size, size.to_string());
                }
            });
        ui.checkbox(&mut app.touch_enabled, tr("screen-touch"))
            .on_hover_text(tr("screen-touch-tip"));
        ui.checkbox(&mut app.color_correction, tr("screen-color-correction"))
            .on_hover_text(tr("screen-color-correction-tip"));
    });

    let (w, h) = (app.monitor.width() as f32, app.monitor.height() as f32);
    let avail = ui.available_size() - Vec2::new(0.0, 22.0);
    let fit = (avail.x / w).min(avail.y / h);
    // Whole-number zoom keeps pixels square and sharp; fall back to fractional on tiny panels.
    let scale = if fit >= 1.0 {
        fit.floor()
    } else {
        fit.max(0.1)
    };
    let size = Vec2::new(w * scale, h * scale);

    let mut response = None;
    ui.vertical_centered(|ui| {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let painter = ui.painter_at(rect.expand(2.0));
        painter.rect_stroke(
            rect.expand(1.0),
            0.0,
            egui::Stroke::new(2.0_f32, Color32::from_gray(70)),
            egui::StrokeKind::Outside,
        );
        if let Some(tex) = &app.texture {
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        // Mark active touches.
        if app.touch_enabled {
            for (i, t) in app.touch.inputs.iter().enumerate() {
                if t.pressed {
                    let p = rect.min
                        + Vec2::new((t.x as f32 + 0.5) * scale, (t.y as f32 + 0.5) * scale);
                    let col = if i == 0 {
                        Color32::from_rgb(255, 200, 0)
                    } else {
                        Color32::from_rgb(0, 200, 255)
                    };
                    painter.circle_stroke(
                        p,
                        (scale * 1.5).max(4.0),
                        egui::Stroke::new(1.5_f32, col),
                    );
                }
            }
        }
        response = Some((rect, resp));
    });
    let (rect, resp) = response.unwrap();

    let pixel = resp.hover_pos().map(|p| {
        let v = (p - rect.min) / scale;
        (
            v.x.floor().clamp(0.0, w - 1.0) as i32,
            v.y.floor().clamp(0.0, h - 1.0) as i32,
        )
    });
    app.hover_pixel = pixel;

    if app.touch_enabled {
        let pos = pixel.map(|(x, y)| (x as f64, y as f64));
        let (primary, secondary, key_e, key_q) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.secondary_down(),
                i.key_down(egui::Key::E),
                i.key_down(egui::Key::Q),
            )
        });
        let on = resp.is_pointer_button_down_on();
        let hovered = resp.hovered();
        // A touch pinned from the command line (--touch) is held until the monitor is used.
        if app.pinned_touch && (on || (hovered && (key_e || key_q))) {
            app.pinned_touch = false;
        }
        if app.pinned_touch {
            return screen_footer(app, ui, scale);
        }
        app.touch.update(
            0,
            (on && primary) || (hovered && key_e) || (app.touch.inputs[0].pressed && key_e),
            pos,
        );
        app.touch.update(
            1,
            (on && secondary) || (hovered && key_q) || (app.touch.inputs[1].pressed && key_q),
            pos,
        );
    }
    screen_footer(app, ui, scale);
}

fn screen_footer(app: &mut AppState, ui: &mut egui::Ui, scale: f32) {
    ui.horizontal(|ui| {
        match app.hover_pixel {
            Some((x, y)) => ui.label(tr_args(
                "screen-pixel",
                &[("x", x.to_string()), ("y", y.to_string())],
            )),
            None => ui.label(tr("screen-pixel-none")),
        };
        ui.separator();
        ui.label(tr_args("screen-scale", &[("scale", format!("{scale:.0}"))]));
        ui.separator();
        if app.touch_enabled {
            ui.weak(tr("screen-touch-help"));
        } else {
            ui.weak(tr("screen-touch-off"));
        }
    });
}

fn inputs_tab(app: &mut AppState, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(tr("inputs-slider-range"));
        ui.add(egui::DragValue::new(&mut app.slider_min).speed(0.1));
        ui.label("..");
        ui.add(egui::DragValue::new(&mut app.slider_max).speed(0.1));
        if app.slider_max <= app.slider_min {
            app.slider_max = app.slider_min + 1.0;
        }
        if ui.button(tr("inputs-reset")).clicked() {
            app.inputs = Default::default();
        }
    });
    let live = app.live_connected();
    if live {
        ui.colored_label(Color32::from_rgb(255, 90, 90), tr("inputs-live-note"));
    } else if app.touch_enabled {
        ui.weak(tr("inputs-touch-note"));
    }
    ui.separator();
    let effective = app.effective_inputs();
    let lock_label = if live {
        tr("inputs-from-game")
    } else {
        tr("inputs-from-monitor")
    };
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("inputs-grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong(tr("col-channel"));
                    ui.strong(tr("col-number"));
                    ui.strong("");
                    ui.strong(tr("col-bool"));
                    ui.end_row();
                    for i in 0..CHANNEL_COUNT {
                        ui.label(format!("{}", i + 1));
                        let num_locked =
                            live || (app.touch_enabled && TOUCH_NUMBER_CHANNELS.contains(&(i + 1)));
                        if num_locked {
                            ui.label(format!("{}", effective.numbers[i]));
                            ui.weak(&lock_label);
                        } else {
                            ui.add(
                                egui::DragValue::new(&mut app.inputs.numbers[i])
                                    .speed(0.01)
                                    .max_decimals(4),
                            );
                            let (lo, hi) = (app.slider_min, app.slider_max);
                            ui.add(
                                egui::Slider::new(&mut app.inputs.numbers[i], lo..=hi)
                                    .show_value(false)
                                    .clamping(egui::SliderClamping::Never),
                            );
                        }
                        let bool_locked =
                            live || (app.touch_enabled && TOUCH_BOOL_CHANNELS.contains(&(i + 1)));
                        if bool_locked {
                            let mut b = effective.bools[i];
                            ui.add_enabled(false, egui::Checkbox::new(&mut b, &lock_label));
                        } else {
                            ui.checkbox(&mut app.inputs.bools[i], "");
                        }
                        ui.end_row();
                    }
                });
        });
}

fn sparkline(ui: &mut egui::Ui, data: &std::collections::VecDeque<f64>) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(140.0, 16.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
    let finite: Vec<f64> = data.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.len() < 2 {
        return;
    }
    let (min, max) = finite
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let range = if max - min < 1e-12 { 1.0 } else { max - min };
    let n = data.len();
    let points: Vec<egui::Pos2> = data
        .iter()
        .enumerate()
        .filter(|(_, v)| v.is_finite())
        .map(|(i, v)| {
            let x = rect.left() + rect.width() * i as f32 / (n - 1).max(1) as f32;
            let y = rect.bottom() - 2.0 - (rect.height() - 4.0) * ((v - min) / range) as f32;
            egui::pos2(x, y)
        })
        .collect();
    painter.add(egui::Shape::line(
        points,
        egui::Stroke::new(1.0_f32, Color32::from_rgb(120, 180, 255)),
    ));
    resp.on_hover_text(tr_args(
        "outputs-range",
        &[("min", format!("{min}")), ("max", format!("{max}"))],
    ));
}

fn outputs_tab(app: &mut AppState, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("outputs-grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong(tr("col-channel"));
                    ui.strong(tr("col-number"));
                    ui.strong(tr("col-history"));
                    ui.strong(tr("col-bool"));
                    ui.end_row();
                    for i in 0..CHANNEL_COUNT {
                        ui.label(format!("{}", i + 1));
                        ui.monospace(format!("{}", app.outputs.numbers[i]));
                        sparkline(ui, &app.history[i]);
                        let on = app.outputs.bools[i];
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        let col = if on {
                            Color32::from_rgb(90, 220, 90)
                        } else {
                            Color32::from_gray(60)
                        };
                        ui.painter().circle_filled(rect.center(), 6.0, col);
                        ui.end_row();
                    }
                });
        });
}

fn properties_tab(app: &mut AppState, ui: &mut egui::Ui) {
    ui.weak(tr("props-note"));
    ui.separator();
    let mut remove = None;
    let mut changed = false;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("props-grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong(tr("props-label"));
                    ui.strong(tr("props-type"));
                    ui.strong(tr("props-value"));
                    ui.strong("");
                    ui.end_row();
                    for (i, (name, value)) in app.props.iter_mut().enumerate() {
                        changed |= ui
                            .add(egui::TextEdit::singleline(name).desired_width(140.0))
                            .changed();
                        let kind = match value {
                            PropValue::Number(_) => 0,
                            PropValue::Bool(_) => 1,
                            PropValue::Text(_) => 2,
                        };
                        let mut new_kind = kind;
                        let names = [
                            tr("props-type-number"),
                            tr("props-type-bool"),
                            tr("props-type-text"),
                        ];
                        egui::ComboBox::from_id_salt(("prop-kind", i))
                            .selected_text(names[kind].clone())
                            .show_ui(ui, |ui| {
                                for (k, n) in names.iter().enumerate() {
                                    ui.selectable_value(&mut new_kind, k, n);
                                }
                            });
                        if new_kind != kind {
                            *value = match new_kind {
                                0 => PropValue::Number(0.0),
                                1 => PropValue::Bool(false),
                                _ => PropValue::Text(String::new()),
                            };
                            changed = true;
                        }
                        changed |= match value {
                            PropValue::Number(n) => {
                                ui.add(egui::DragValue::new(n).speed(0.1)).changed()
                            }
                            PropValue::Bool(b) => ui.checkbox(b, "").changed(),
                            PropValue::Text(t) => ui
                                .add(egui::TextEdit::singleline(t).desired_width(160.0))
                                .changed(),
                        };
                        if ui
                            .small_button("x")
                            .on_hover_text(tr("props-remove"))
                            .clicked()
                        {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if ui.button(tr("props-add")).clicked() {
                let n = app.props.len() + 1;
                app.props.push((
                    tr_args("props-default-name", &[("n", n.to_string())]),
                    PropValue::Number(0.0),
                ));
                changed = true;
            }
        });
    if let Some(i) = remove {
        app.props.remove(i);
        changed = true;
    }
    if changed {
        app.props_dirty = true;
    }
}

fn console_tab(app: &mut AppState, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if ui.button(tr("console-clear")).clicked() {
            app.log.clear();
        }
        ui.checkbox(&mut app.log_autoscroll, tr("console-autoscroll"));
        ui.weak(tr_args(
            "console-lines",
            &[("count", app.log.len().to_string())],
        ));
    });
    ui.separator();
    let row_h = ui.text_style_height(&egui::TextStyle::Monospace);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(app.log_autoscroll)
        .show_rows(ui, row_h, app.log.len(), |ui, range| {
            for e in app.log.range(range) {
                let (level, color) = match e.level {
                    LogLevel::Script => (tr("level-script"), ui.visuals().text_color()),
                    LogLevel::Info => (tr("level-info"), Color32::from_rgb(130, 170, 230)),
                    LogLevel::Warning => (tr("level-warning"), Color32::from_rgb(230, 180, 70)),
                    LogLevel::Error => (tr("level-error"), Color32::from_rgb(240, 90, 90)),
                };
                let first_line = e.text.lines().next().unwrap_or("");
                let more = e.text.lines().count() > 1;
                let label = ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "{:>6} {level}: {first_line}{}",
                            e.tick,
                            if more { " ..." } else { "" }
                        ))
                        .monospace()
                        .color(color),
                    )
                    .truncate(),
                );
                if more {
                    label.on_hover_text(egui::RichText::new(&e.text).monospace());
                }
            }
        });
}

fn live_tab(app: &mut AppState, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.live_enabled, tr("live-enable"))
            .on_hover_text(tr("live-enable-tip"));
        ui.label(tr("live-port"));
        ui.add_enabled(
            !app.live_enabled,
            egui::DragValue::new(&mut app.live_port).range(1..=65535),
        );
    });
    ui.horizontal(|ui| {
        ui.label(tr("live-mode"));
        ui.radio_value(&mut app.live_mode, LiveMode::Proxy, tr("live-mode-proxy"))
            .on_hover_text(tr("live-mode-proxy-tip"));
        ui.radio_value(
            &mut app.live_mode,
            LiveMode::Observe,
            tr("live-mode-observe"),
        )
        .on_hover_text(tr("live-mode-observe-tip"));
    });
    ui.horizontal(|ui| {
        if ui
            .button(tr("live-copy"))
            .on_hover_text(tr("live-copy-tip"))
            .clicked()
        {
            ui.ctx().copy_text(bridge_script(app.live_port));
            app.live_copied = Some(std::time::Instant::now());
        }
        if app
            .live_copied
            .is_some_and(|t| t.elapsed().as_secs_f32() < 3.0)
        {
            ui.weak(tr("live-copied"));
        }
    });
    ui.separator();

    let st = &app.live_status;
    let (state, color) = if let Some(e) = &app.live_error {
        (
            tr_args("live-state-error", &[("error", e.clone())]),
            Color32::from_rgb(240, 90, 90),
        )
    } else if !app.live_running() {
        (tr("live-state-off"), ui.visuals().weak_text_color())
    } else if st.connected() {
        (tr("live-state-connected"), Color32::from_rgb(110, 200, 110))
    } else if st.last_contact.is_some() {
        (tr("live-state-lost"), Color32::from_rgb(230, 180, 70))
    } else {
        (tr("live-state-waiting"), Color32::from_rgb(230, 200, 80))
    };
    ui.colored_label(color, state);
    if app.live_running() {
        egui::Grid::new("live-stats").num_columns(2).show(ui, |ui| {
            ui.label(tr("live-rate"));
            ui.label(tr_args(
                "live-rate-value",
                &[("rate", st.samples_per_sec.to_string())],
            ))
            .on_hover_text(tr("live-rate-tip"));
            ui.end_row();
            ui.label(tr("live-lag"));
            match st.lag_ticks {
                Some(l) => ui.label(tr_args("live-lag-value", &[("ticks", l.to_string())])),
                None => ui.label("-"),
            }
            .on_hover_text(tr("live-lag-tip"));
            ui.end_row();
            ui.label(tr("live-last-contact"));
            match st.last_contact {
                Some(t) => ui.label(tr_args(
                    "live-seconds-ago",
                    &[("seconds", format!("{:.1}", t.elapsed().as_secs_f32()))],
                )),
                None => ui.label(tr("live-never")),
            };
            ui.end_row();
            ui.label(tr("live-requests"));
            let r = ui.label(tr_args(
                "live-requests-value",
                &[
                    ("ok", st.received.to_string()),
                    ("bad", st.malformed.to_string()),
                ],
            ));
            if let Some(e) = &st.last_malformed {
                r.on_hover_text(e);
            }
            ui.end_row();
        });
    }
    ui.collapsing(tr("live-howto-title"), |ui| {
        ui.label(tr("live-howto"));
    });
    ui.separator();
    ui.strong(tr("live-inputs-title"));
    let inputs = st.inputs.clone();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("live-grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong(tr("col-channel"));
                    ui.strong(tr("col-number"));
                    ui.strong(tr("col-history"));
                    ui.strong(tr("col-bool"));
                    ui.end_row();
                    for i in 0..CHANNEL_COUNT {
                        ui.label(format!("{}", i + 1));
                        ui.monospace(format!("{}", inputs.numbers[i]));
                        sparkline(ui, &app.live_history[i]);
                        lamp(ui, inputs.bools[i]);
                        ui.end_row();
                    }
                });
        });
}

fn lamp(ui: &mut egui::Ui, on: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    let col = if on {
        Color32::from_rgb(90, 220, 90)
    } else {
        Color32::from_gray(60)
    };
    ui.painter().circle_filled(rect.center(), 6.0, col);
}
