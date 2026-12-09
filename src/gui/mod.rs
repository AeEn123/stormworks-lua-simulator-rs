//! egui front end: monitor canvas with touch, I/O panels, properties, console.

mod tabs;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use eframe::{NativeOptions, egui};
use egui_dock::{DockArea, DockState, NodeIndex, Style};

use crate::live::{LiveMode, LiveServer, LiveStatus};
use crate::locale::{tr, tr_args};
use crate::screen::MonitorSize;
use crate::screen::raster::{Canvas, RenderOptions, Renderer};
use crate::sim::touch::Touch;
use crate::sim::{
    CHANNEL_COUNT, CHAR_LIMIT, Composite, Config, LogEntry, LogLevel, PropValue, Simulator,
    TICKS_PER_SECOND,
};

/// Output history kept for the per-channel plots (4 seconds at 60 ticks/s).
const HISTORY_LEN: usize = 240;
const MAX_LOG_LINES: usize = 5000;
/// Never run more than this many ticks in one frame, so a slow frame can't snowball.
const MAX_TICKS_PER_FRAME: u32 = 4;

#[derive(Clone, Debug, Default)]
pub struct LaunchOptions {
    pub script: Option<PathBuf>,
    pub monitor: MonitorSize,
    pub properties: Vec<(String, PropValue)>,
    pub inputs: Composite,
    pub allow_http: bool,
    pub color_correction: bool,
    /// Start with the monitor touch composite wired into the inputs.
    pub touch_composite: bool,
    /// Hold touch input 1 at this pixel until the monitor is clicked.
    pub touch: Option<(f64, f64)>,
    /// Save a window screenshot after a short delay, then exit.
    pub screenshot: Option<PathBuf>,
    pub screenshot_delay: f64,
    /// Start the live debugging server.
    pub live: bool,
    pub live_port: u16,
    pub live_mode: LiveMode,
}

pub fn run(opts: LaunchOptions) -> eframe::Result<()> {
    let options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title(tr("app-title")),
        ..Default::default()
    };
    eframe::run_native(
        &tr("app-title"),
        options,
        Box::new(|_cc| Ok(Box::new(App::new(opts)))),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tab {
    Screen,
    Inputs,
    Outputs,
    Properties,
    Console,
    Live,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    NoScript,
    Running,
    Error(String),
}

pub(crate) struct AppState {
    pub script_path: Option<PathBuf>,
    pub path_input: String,
    pub source_chars: usize,
    pub sim: Option<Simulator>,
    pub status: Status,
    pub paused: bool,
    pub step_requested: bool,

    pub inputs: Composite,
    pub outputs: Composite,
    pub history: Vec<VecDeque<f64>>,
    pub slider_min: f64,
    pub slider_max: f64,

    pub props: Vec<(String, PropValue)>,
    pub props_dirty: bool,

    pub monitor: MonitorSize,
    pub live_enabled: bool,
    pub live_port: u16,
    pub live_mode: LiveMode,
    live_server: Option<LiveServer>,
    pub live_status: LiveStatus,
    pub live_error: Option<String>,
    pub live_history: Vec<VecDeque<f64>>,
    pub live_copied: Option<Instant>,

    pub touch_enabled: bool,
    pub touch: Touch,
    pub pinned_touch: bool,
    pub hover_pixel: Option<(i32, i32)>,
    pub color_correction: bool,
    pub allow_http: bool,

    pub auto_reload: bool,
    last_mtime: Option<SystemTime>,
    last_watch: Instant,

    pub log: VecDeque<LogEntry>,
    pub log_autoscroll: bool,

    renderer: Renderer,
    pub canvas: Canvas,
    pub texture: Option<egui::TextureHandle>,
    accumulator: f64,
    last_frame: Instant,
}

impl AppState {
    fn new(opts: &LaunchOptions) -> Self {
        Self {
            script_path: None,
            path_input: String::new(),
            source_chars: 0,
            sim: None,
            status: Status::NoScript,
            paused: false,
            step_requested: false,
            inputs: opts.inputs.clone(),
            outputs: Composite::default(),
            history: vec![VecDeque::with_capacity(HISTORY_LEN); CHANNEL_COUNT],
            slider_min: -1.0,
            slider_max: 1.0,
            props: opts.properties.clone(),
            props_dirty: false,
            monitor: opts.monitor,
            live_enabled: opts.live,
            live_port: if opts.live_port == 0 {
                crate::live::DEFAULT_PORT
            } else {
                opts.live_port
            },
            live_mode: opts.live_mode,
            live_server: None,
            live_status: LiveStatus::default(),
            live_error: None,
            live_history: vec![VecDeque::with_capacity(HISTORY_LEN); CHANNEL_COUNT],
            live_copied: None,
            touch_enabled: opts.touch.is_some() || opts.touch_composite,
            touch: {
                let mut t = Touch::default();
                if let Some(p) = opts.touch {
                    t.update(0, true, Some(p));
                }
                t
            },
            pinned_touch: opts.touch.is_some(),
            hover_pixel: None,
            color_correction: opts.color_correction,
            allow_http: opts.allow_http,
            auto_reload: true,
            last_mtime: None,
            last_watch: Instant::now(),
            log: VecDeque::new(),
            log_autoscroll: true,
            renderer: Renderer::default(),
            canvas: Canvas::new(opts.monitor.width(), opts.monitor.height()),
            texture: None,
            accumulator: 0.0,
            last_frame: Instant::now(),
        }
    }

    pub fn push_log(&mut self, entries: impl IntoIterator<Item = LogEntry>) {
        for e in entries {
            if self.log.len() >= MAX_LOG_LINES {
                self.log.pop_front();
            }
            self.log.push_back(e);
        }
    }

    fn info(&mut self, text: String) {
        let tick = self.sim.as_ref().map(|s| s.tick_count()).unwrap_or(0);
        self.push_log([LogEntry {
            tick,
            level: LogLevel::Info,
            text,
        }]);
    }

    /// The composite the script actually sees: user inputs with the monitor touch channels on top.
    pub fn effective_inputs(&self) -> Composite {
        // While the in-game bridge is connected its inputs replace the manual ones (and the
        // simulated touch: wire the real monitor into the bridge for in-game touch).
        if self.live_connected() {
            return self.live_status.inputs.clone();
        }
        let mut c = self.inputs.clone();
        if self.touch_enabled {
            self.touch
                .apply(&mut c, self.monitor.width(), self.monitor.height());
        }
        c
    }

    pub fn load_script(&mut self, path: PathBuf) {
        self.path_input = path.display().to_string();
        self.script_path = Some(path);
        self.reload();
    }

    pub fn reload(&mut self) {
        let Some(path) = self.script_path.clone() else {
            return;
        };
        self.last_mtime = mtime(&path);
        let source = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                let msg = tr_args(
                    "error-reading-script",
                    &[
                        ("file", path.display().to_string()),
                        ("error", e.to_string()),
                    ],
                );
                self.push_log([LogEntry {
                    tick: 0,
                    level: LogLevel::Error,
                    text: msg.clone(),
                }]);
                self.status = Status::Error(msg);
                self.sim = None;
                return;
            }
        };
        self.source_chars = source.chars().count();
        let mut sim = match Simulator::new(Config {
            allow_http: self.allow_http,
            ..Config::default()
        }) {
            Ok(s) => s,
            Err(e) => {
                self.status = Status::Error(e.to_string());
                return;
            }
        };
        sim.set_properties(self.props.clone());
        sim.set_inputs(&self.effective_inputs());
        self.outputs = Composite::default();
        for h in &mut self.history {
            h.clear();
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.info(tr_args("log-reloaded", &[("file", name.clone())]));
        let result = sim.load(&source, &name);
        let log = sim.take_log();
        self.push_log(log);
        self.status = match result {
            Ok(()) => Status::Running,
            Err(e) => Status::Error(e),
        };
        self.sim = Some(sim);
        self.accumulator = 0.0;
    }

    fn watch_file(&mut self) {
        if !self.auto_reload || self.last_watch.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.last_watch = Instant::now();
        if let Some(path) = &self.script_path {
            let m = mtime(path);
            if m.is_some() && m != self.last_mtime {
                self.reload();
            }
        }
    }

    pub fn live_connected(&self) -> bool {
        self.live_server.is_some() && self.live_status.connected()
    }

    pub fn live_running(&self) -> bool {
        self.live_server.is_some()
    }

    /// Start/stop the live server to match the settings and refresh its status.
    fn update_live(&mut self) {
        let wanted = self.live_enabled.then_some(self.live_port);
        let current = self.live_server.as_ref().map(|s| s.port());
        if wanted != current {
            self.live_server = None;
            self.live_error = None;
            self.live_status = LiveStatus::default();
            if let Some(port) = wanted {
                match LiveServer::start(port, self.live_mode) {
                    Ok(s) => {
                        self.info(tr_args("log-live-started", &[("port", port.to_string())]));
                        self.live_server = Some(s);
                    }
                    Err(e) => {
                        self.live_error = Some(e.to_string());
                        self.live_enabled = false;
                        let msg = tr_args(
                            "log-live-failed",
                            &[("port", port.to_string()), ("error", e.to_string())],
                        );
                        self.push_log([LogEntry {
                            tick: 0,
                            level: LogLevel::Error,
                            text: msg,
                        }]);
                    }
                }
            }
        }
        let Some(server) = &self.live_server else {
            return;
        };
        server.set_mode(self.live_mode);
        if !self.running() {
            // No script running: tell the bridge to switch its outputs off.
            server.set_outputs(&Composite::default());
        }
        let status = server.status();
        if status.received != self.live_status.received {
            for (i, h) in self.live_history.iter_mut().enumerate() {
                if h.len() >= HISTORY_LEN {
                    h.pop_front();
                }
                h.push_back(status.inputs.numbers[i]);
            }
        }
        self.live_status = status;
    }

    fn running(&self) -> bool {
        self.status == Status::Running && self.sim.is_some()
    }

    fn step_simulation(&mut self, dt: f64) {
        if !self.running() {
            return;
        }
        if self.props_dirty {
            let props = self.props.clone();
            if let Some(sim) = &mut self.sim {
                sim.set_properties(props);
            }
            self.props_dirty = false;
        }
        let mut ticks = 0;
        if self.paused {
            if self.step_requested {
                ticks = 1;
            }
            self.accumulator = 0.0;
        } else {
            self.accumulator += dt;
            let step = 1.0 / TICKS_PER_SECOND;
            while self.accumulator >= step && ticks < MAX_TICKS_PER_FRAME {
                self.accumulator -= step;
                ticks += 1;
            }
            if ticks == MAX_TICKS_PER_FRAME {
                self.accumulator = 0.0;
            }
        }
        self.step_requested = false;
        for _ in 0..ticks {
            let inputs = self.effective_inputs();
            let Some(sim) = &mut self.sim else { return };
            sim.set_inputs(&inputs);
            let result = sim.tick();
            let outputs = sim.outputs();
            let log = sim.take_log();
            self.push_log(log);
            for (i, h) in self.history.iter_mut().enumerate() {
                if h.len() >= HISTORY_LEN {
                    h.pop_front();
                }
                h.push_back(outputs.numbers[i]);
            }
            if let Some(server) = &self.live_server {
                server.set_outputs(&outputs);
            }
            self.outputs = outputs;
            if let Err(e) = result {
                self.status = Status::Error(e);
                return;
            }
        }
    }

    /// Call onDraw (also while paused: the game keeps drawing when paused) and upload the frame.
    fn render_screen(&mut self, ctx: &egui::Context) {
        let (w, h) = (self.monitor.width(), self.monitor.height());
        let opts = RenderOptions {
            color_correction: self.color_correction,
        };
        if self.running() {
            let sim = self.sim.as_mut().unwrap();
            let result = sim.draw(w, h);
            let log = sim.take_log();
            self.push_log(log);
            match result {
                Ok(frame) => self.canvas = self.renderer.render(&frame, w, h, opts),
                Err(e) => self.status = Status::Error(e),
            }
        } else if self.canvas.width != w || self.canvas.height != h {
            self.canvas = Canvas::new(w, h);
        }
        let image =
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &self.canvas.pixels);
        match &mut self.texture {
            Some(t) => t.set(image, egui::TextureOptions::NEAREST),
            None => {
                self.texture =
                    Some(ctx.load_texture("monitor", image, egui::TextureOptions::NEAREST))
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr("toolbar-script"));
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.path_input)
                    .desired_width(360.0)
                    .hint_text(tr("toolbar-script-hint")),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(tr("toolbar-load")).clicked() || enter {
                let p = PathBuf::from(self.path_input.trim());
                self.load_script(p);
            }
            if ui
                .add_enabled(
                    self.script_path.is_some(),
                    egui::Button::new(tr("toolbar-reload")),
                )
                .on_hover_text(tr("toolbar-reload-tip"))
                .clicked()
            {
                self.reload();
            }
            ui.checkbox(&mut self.auto_reload, tr("toolbar-auto-reload"))
                .on_hover_text(tr("toolbar-auto-reload-tip"));
            ui.separator();
            let pause_label = if self.paused {
                tr("toolbar-resume")
            } else {
                tr("toolbar-pause")
            };
            if ui.button(pause_label).clicked() {
                self.paused = !self.paused;
            }
            if ui
                .add_enabled(
                    self.paused && self.running(),
                    egui::Button::new(tr("toolbar-step")),
                )
                .on_hover_text(tr("toolbar-step-tip"))
                .clicked()
            {
                self.step_requested = true;
            }
        });
        ui.horizontal(|ui| {
            let mut http = self.allow_http;
            if ui
                .checkbox(&mut http, tr("toolbar-allow-http"))
                .on_hover_text(tr("toolbar-allow-http-tip"))
                .changed()
            {
                self.allow_http = http;
                if let Some(sim) = &mut self.sim {
                    sim.config.allow_http = http;
                }
            }
            if self.live_running() {
                ui.separator();
                if self.live_connected() {
                    ui.colored_label(egui::Color32::from_rgb(255, 90, 90), tr("status-live"))
                        .on_hover_text(tr("status-live-tip"));
                } else {
                    ui.colored_label(ui.visuals().weak_text_color(), tr("status-live-waiting"));
                }
            }
            ui.separator();
            let tick = self.sim.as_ref().map(|s| s.tick_count()).unwrap_or(0);
            ui.label(tr_args("status-tick", &[("tick", tick.to_string())]));
            ui.separator();
            let chars = tr_args(
                "status-chars",
                &[
                    ("count", self.source_chars.to_string()),
                    ("limit", CHAR_LIMIT.to_string()),
                ],
            );
            if self.source_chars > CHAR_LIMIT {
                ui.colored_label(egui::Color32::from_rgb(230, 160, 60), chars)
                    .on_hover_text(tr("status-chars-tip"));
            } else {
                ui.label(chars).on_hover_text(tr("status-chars-tip"));
            }
            ui.separator();
            let (text, color) = match &self.status {
                Status::NoScript => (tr("status-no-script"), ui.visuals().weak_text_color()),
                Status::Running if self.paused => {
                    (tr("status-paused"), egui::Color32::from_rgb(230, 200, 80))
                }
                Status::Running => (tr("status-running"), egui::Color32::from_rgb(110, 200, 110)),
                Status::Error(_) => (tr("status-error"), egui::Color32::from_rgb(240, 90, 90)),
            };
            ui.colored_label(color, text);
        });
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

struct App {
    dock: DockState<Tab>,
    state: AppState,
    screenshot: Option<PathBuf>,
    screenshot_delay: Duration,
    started: Instant,
    screenshot_requested: bool,
}

impl App {
    fn new(opts: LaunchOptions) -> Self {
        let mut dock = DockState::new(vec![Tab::Screen]);
        let surface = dock.main_surface_mut();
        let right_tabs = if opts.live {
            vec![Tab::Live, Tab::Inputs, Tab::Properties]
        } else {
            vec![Tab::Inputs, Tab::Properties, Tab::Live]
        };
        let [left, right] = surface.split_right(NodeIndex::root(), 0.56, right_tabs);
        let [_, _] = surface.split_below(right, 0.55, vec![Tab::Outputs]);
        let [_, _] = surface.split_below(left, 0.72, vec![Tab::Console]);

        let mut state = AppState::new(&opts);
        state.info(tr("log-welcome"));
        if let Some(p) = opts.script.clone() {
            state.load_script(p);
        }
        Self {
            dock,
            state,
            screenshot: opts.screenshot,
            screenshot_delay: Duration::from_secs_f64(opts.screenshot_delay.max(0.5)),
            started: Instant::now(),
            screenshot_requested: false,
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        if self.started.elapsed() > self.screenshot_delay && !self.screenshot_requested {
            self.screenshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            let [w, h] = image.size;
            let canvas = Canvas {
                width: w as u32,
                height: h as u32,
                pixels: image.as_raw().to_vec(),
            };
            if let Err(e) = canvas.write_png(&path, 1) {
                eprintln!("{e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let dt = (now - self.state.last_frame).as_secs_f64();
        self.state.last_frame = now;

        if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
            self.state.load_script(path);
        }
        self.state.watch_file();
        self.state.update_live();
        self.state.step_simulation(dt);
        self.state.render_screen(ctx);

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| self.state.toolbar(ui));
        if let Status::Error(e) = &self.state.status {
            let e = e.clone();
            egui::TopBottomPanel::top("error").show(ctx, |ui| {
                ui.colored_label(egui::Color32::from_rgb(240, 90, 90), tr("error-banner"));
                egui::ScrollArea::vertical()
                    .max_height(90.0)
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(e).monospace()).wrap());
                    });
            });
        }
        DockArea::new(&mut self.dock)
            .style(Style::from_egui(ctx.style().as_ref()))
            .show_close_buttons(false)
            .show_leaf_close_all_buttons(false)
            .show(
                ctx,
                &mut tabs::Viewer {
                    app: &mut self.state,
                },
            );

        self.handle_screenshot(ctx);
        ctx.request_repaint();
    }
}
