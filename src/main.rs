#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use clap::Parser;

use stormworks_lua_simulator_rs::gui::{self, LaunchOptions};
use stormworks_lua_simulator_rs::headless::{self, RunOptions};
use stormworks_lua_simulator_rs::screen::MonitorSize;
use stormworks_lua_simulator_rs::sim::{Composite, PropValue};

#[derive(Parser)]
#[command(version, about = "Simulator for Stormworks Lua microcontroller scripts", long_about = None)]
struct Args {
    /// Lua script to load
    script: Option<PathBuf>,

    /// Run without a window: simulate --ticks ticks, print debug.log output and the final outputs
    #[arg(long)]
    headless: bool,

    /// Number of ticks to run in --headless mode (60 ticks = 1 second)
    #[arg(long, default_value_t = 60)]
    ticks: u64,

    /// Monitor size in blocks (1x1, 2x1, 2x2, 3x2, 3x3, 5x3, 9x5) or pixels (e.g. 96x64)
    #[arg(long, default_value = "2x2", value_parser = parse_monitor)]
    monitor: MonitorSize,

    /// Property for property.get*: NAME=VALUE (true/false = bool, numbers = number, else text). Repeatable
    #[arg(long = "prop", value_name = "NAME=VALUE")]
    props: Vec<String>,

    /// Text property, never converted to a number or bool: NAME=VALUE. Repeatable
    #[arg(long = "prop-text", value_name = "NAME=VALUE")]
    text_props: Vec<String>,

    /// Number input channel: CHANNEL=VALUE, e.g. --number 1=0.5. Repeatable
    #[arg(long = "number", value_name = "CH=VALUE")]
    numbers: Vec<String>,

    /// On/off input channel: CHANNEL=true|false. Repeatable
    #[arg(long = "bool", value_name = "CH=BOOL")]
    bools: Vec<String>,

    /// Hold monitor touch input 1 at pixel X,Y (in the GUI: until you click the monitor)
    #[arg(long, value_name = "X,Y")]
    touch: Option<String>,

    /// Start with the monitor's touch composite wired into the inputs (GUI; --touch implies it)
    #[arg(long)]
    touch_composite: bool,

    /// Allow async.httpGet to make real requests to 127.0.0.1 (off by default)
    #[arg(long)]
    allow_http: bool,

    /// Disable the approximate monitor colour correction
    #[arg(long)]
    no_color_correction: bool,

    /// Save the last monitor frame as PNG (headless)
    #[arg(long, value_name = "FILE")]
    screenshot: Option<PathBuf>,

    /// Pixel scale for --screenshot
    #[arg(long, default_value_t = 4)]
    scale: u32,

    /// Save a screenshot of the whole window after a few seconds, then exit (for docs)
    #[arg(long, value_name = "FILE", hide = true)]
    gui_screenshot: Option<PathBuf>,

    /// Seconds to wait before --gui-screenshot
    #[arg(long, default_value_t = 4.0, hide = true)]
    gui_screenshot_delay: f64,

    /// Start the live in-game debugging server (127.0.0.1 only), for examples/live_bridge.lua
    #[arg(long)]
    live: bool,

    /// Port for --live
    #[arg(long, default_value_t = stormworks_lua_simulator_rs::live::DEFAULT_PORT)]
    live_port: u16,

    /// With --live: only receive and plot the game's inputs, send no outputs back
    #[arg(long)]
    observe: bool,

    /// Headless: run at 60 ticks per second of real time instead of as fast as possible
    #[arg(long)]
    realtime: bool,
}

fn parse_monitor(s: &str) -> Result<MonitorSize, String> {
    MonitorSize::parse(s).ok_or_else(|| format!("invalid monitor size '{s}'"))
}

fn split_pair(s: &str) -> Result<(&str, &str), String> {
    s.split_once('=')
        .ok_or_else(|| format!("expected NAME=VALUE, got '{s}'"))
}

fn build(args: &Args) -> Result<(Vec<(String, PropValue)>, Composite, Option<(f64, f64)>), String> {
    let mut props = Vec::new();
    for p in &args.props {
        let (k, v) = split_pair(p)?;
        props.push((k.to_owned(), PropValue::guess(v)));
    }
    for p in &args.text_props {
        let (k, v) = split_pair(p)?;
        props.push((k.to_owned(), PropValue::Text(v.to_owned())));
    }
    let mut inputs = Composite::default();
    for n in &args.numbers {
        let (k, v) = split_pair(n)?;
        let ch: f64 = k.parse().map_err(|_| format!("bad channel '{k}'"))?;
        let val: f64 = v.parse().map_err(|_| format!("bad number '{v}'"))?;
        if !inputs.set_number(ch, val) {
            return Err(format!("channel {k} is not between 1 and 32"));
        }
    }
    for b in &args.bools {
        let (k, v) = split_pair(b)?;
        let ch: f64 = k.parse().map_err(|_| format!("bad channel '{k}'"))?;
        let val: bool = v.parse().map_err(|_| format!("bad bool '{v}'"))?;
        if !inputs.set_bool(ch, val) {
            return Err(format!("channel {k} is not between 1 and 32"));
        }
    }
    let touch = match &args.touch {
        Some(t) => {
            let (x, y) = t
                .split_once(',')
                .ok_or_else(|| format!("expected X,Y, got '{t}'"))?;
            Some((
                x.trim().parse().map_err(|_| "bad touch X")?,
                y.trim().parse().map_err(|_| "bad touch Y")?,
            ))
        }
        None => None,
    };
    Ok((props, inputs, touch))
}

fn main() {
    let args = Args::parse();
    let (properties, inputs, touch) = match build(&args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };

    if args.headless {
        let Some(script) = args.script.clone() else {
            eprintln!("--headless needs a script");
            std::process::exit(2);
        };
        let opts = RunOptions {
            script,
            ticks: args.ticks,
            monitor: args.monitor,
            properties,
            inputs,
            touch,
            allow_http: args.allow_http,
            color_correction: !args.no_color_correction,
            screenshot: args.screenshot.clone(),
            scale: args.scale,
            realtime: args.realtime,
        };
        std::process::exit(headless::run(&opts));
    }

    let launch = LaunchOptions {
        script: args.script,
        monitor: args.monitor,
        properties,
        inputs,
        allow_http: args.allow_http,
        color_correction: !args.no_color_correction,
        touch,
        touch_composite: args.touch_composite,
        screenshot: args.gui_screenshot,
        screenshot_delay: args.gui_screenshot_delay,
        live: args.live,
        live_port: args.live_port,
        live_mode: if args.observe {
            stormworks_lua_simulator_rs::live::LiveMode::Observe
        } else {
            stormworks_lua_simulator_rs::live::LiveMode::Proxy
        },
    };
    if let Err(e) = gui::run(launch) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
