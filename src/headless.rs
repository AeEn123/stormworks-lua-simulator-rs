//! Headless runner: run a script for N ticks without a window, print `debug.log` output and the
//! final composite outputs, and optionally save the last monitor frame as a PNG.

use std::path::PathBuf;

use crate::locale::{tr, tr_args};
use crate::screen::MonitorSize;
use crate::screen::raster::{Canvas, RenderOptions, Renderer};
use crate::sim::touch::Touch;
use crate::sim::{Composite, Config, LogEntry, LogLevel, PropValue, Simulator};

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub script: PathBuf,
    pub ticks: u64,
    pub monitor: MonitorSize,
    pub properties: Vec<(String, PropValue)>,
    pub inputs: Composite,
    /// Hold touch input 1 at this pixel for the whole run.
    pub touch: Option<(f64, f64)>,
    pub allow_http: bool,
    pub color_correction: bool,
    pub screenshot: Option<PathBuf>,
    pub scale: u32,
    /// Pace ticks at 60 per second of wall-clock time.
    pub realtime: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            script: PathBuf::new(),
            ticks: 60,
            monitor: MonitorSize::new(2, 2),
            properties: Vec::new(),
            inputs: Composite::default(),
            touch: None,
            allow_http: false,
            color_correction: true,
            screenshot: None,
            scale: 4,
            realtime: false,
        }
    }
}

pub struct Report {
    pub outputs: Composite,
    pub log: Vec<LogEntry>,
    pub last_frame: Option<Canvas>,
    pub error: Option<String>,
}

/// Run a script source. `on_log` sees every log line as it is produced.
pub fn run_source(
    source: &str,
    name: &str,
    opts: &RunOptions,
    mut on_log: impl FnMut(&LogEntry),
) -> Report {
    let mut log = Vec::new();
    let mut push = |entries: Vec<LogEntry>, log: &mut Vec<LogEntry>| {
        for e in entries {
            on_log(&e);
            log.push(e);
        }
    };
    let mut sim = match Simulator::new(Config {
        allow_http: opts.allow_http,
        ..Config::default()
    }) {
        Ok(s) => s,
        Err(e) => {
            return Report {
                outputs: Composite::default(),
                log,
                last_frame: None,
                error: Some(e.to_string()),
            };
        }
    };
    sim.set_properties(opts.properties.clone());
    let (w, h) = (opts.monitor.width(), opts.monitor.height());
    let mut renderer = Renderer::default();
    let render_opts = RenderOptions {
        color_correction: opts.color_correction,
    };
    let mut last_frame = None;
    let mut error = sim.load(source, name).err();
    push(sim.take_log(), &mut log);

    if error.is_none() {
        let mut touch = Touch::default();
        if let Some((x, y)) = opts.touch {
            touch.update(0, true, Some((x, y)));
        }
        let start = std::time::Instant::now();
        for n in 0..opts.ticks {
            if opts.realtime {
                let due = start
                    + std::time::Duration::from_secs_f64(n as f64 / crate::sim::TICKS_PER_SECOND);
                if let Some(wait) = due.checked_duration_since(std::time::Instant::now()) {
                    std::thread::sleep(wait);
                }
            }
            let mut inputs = opts.inputs.clone();
            if opts.touch.is_some() {
                touch.apply(&mut inputs, w, h);
            }
            sim.set_inputs(&inputs);
            let result = sim.tick().and_then(|_| {
                if sim.has_on_draw() {
                    let frame = sim.draw(w, h)?;
                    last_frame = Some(frame);
                }
                Ok(())
            });
            push(sim.take_log(), &mut log);
            if let Err(e) = result {
                error = Some(e);
                break;
            }
        }
    }

    let canvas = last_frame.map(|f| renderer.render(&f, w, h, render_opts));
    Report {
        outputs: sim.outputs(),
        log,
        last_frame: canvas,
        error,
    }
}

pub fn format_log(e: &LogEntry) -> String {
    let level = match e.level {
        LogLevel::Script => tr("level-script"),
        LogLevel::Info => tr("level-info"),
        LogLevel::Warning => tr("level-warning"),
        LogLevel::Error => tr("level-error"),
    };
    format!("[{:>6}] {level}: {}", e.tick, e.text)
}

/// CLI entry point. Returns the process exit code.
pub fn run(opts: &RunOptions) -> i32 {
    let source = match std::fs::read_to_string(&opts.script) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "{}",
                tr_args(
                    "error-reading-script",
                    &[
                        ("file", opts.script.display().to_string()),
                        ("error", e.to_string())
                    ]
                )
            );
            return 2;
        }
    };
    let name = opts
        .script
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let report = run_source(&source, &name, opts, |e| println!("{}", format_log(e)));

    println!("{}", tr("headless-outputs"));
    let o = &report.outputs;
    let mut any = false;
    for i in 0..o.numbers.len() {
        if o.numbers[i] != 0.0 || o.bools[i] {
            any = true;
            println!("  {:>2}: {:<14} {}", i + 1, o.numbers[i], o.bools[i]);
        }
    }
    if !any {
        println!("  {}", tr("headless-outputs-none"));
    }

    if let Some(path) = &opts.screenshot {
        match &report.last_frame {
            Some(c) => match c.write_png(path, opts.scale) {
                Ok(()) => println!(
                    "{}",
                    tr_args(
                        "headless-screenshot-saved",
                        &[("file", path.display().to_string())]
                    )
                ),
                Err(e) => eprintln!(
                    "{}",
                    tr_args("headless-screenshot-failed", &[("error", e.to_string())])
                ),
            },
            None => eprintln!("{}", tr("headless-no-frame")),
        }
    }

    if report.error.is_some() { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_reaches_script() {
        let opts = RunOptions {
            ticks: 2,
            monitor: MonitorSize::new(3, 2),
            touch: Some((7.0, 9.0)),
            ..Default::default()
        };
        let r = run_source(
            "function onTick() output.setNumber(1, input.getNumber(1)) output.setNumber(2, input.getNumber(4)) output.setBool(1, input.getBool(1)) end",
            "t.lua",
            &opts,
            |_| {},
        );
        assert!(r.error.is_none());
        assert_eq!(r.outputs.numbers[0], 96.0);
        assert_eq!(r.outputs.numbers[1], 9.0);
        assert!(r.outputs.bools[0]);
    }

    #[test]
    fn reports_errors() {
        let r = run_source(
            "function onTick() nosuch() end",
            "e.lua",
            &RunOptions::default(),
            |_| {},
        );
        assert!(r.error.unwrap().contains("nosuch"));
    }
}
