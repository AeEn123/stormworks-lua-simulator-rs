//! The microcontroller simulator core. No GUI code lives here so it can be driven from tests,
//! the headless CLI and the egui front end alike.

mod api;
pub mod channels;
pub mod http;
pub mod touch;

use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::prelude::*;

pub use channels::{CHANNEL_COUNT, Composite};
use http::{HttpClient, HttpRequest};

use crate::locale::tr_args;
use crate::screen::{DrawCall, MapColors, Rgba};

/// The in-game help: "Your script has a max execution time of 1000 milliseconds".
pub const DEFAULT_TIMEOUT: Duration = Duration::from_millis(1000);
/// Stormworks logic runs at 60 ticks per second.
pub const TICKS_PER_SECOND: f64 = 60.0;
/// Character limit per Lua script component. The fandom wiki says 4096; I could not confirm
/// whether newer game versions raised it, so it is only used for a warning.
pub const CHAR_LIMIT: usize = 4096;

/// Globals the game exposes. The in-game help lists pairs, ipairs, next, tostring, tonumber and the
/// math/table/string libraries; `type` also works (Japanese wiki, LifeBoatAPI, Pony IDE).
pub const ALLOWED_GLOBALS: [&str; 9] = [
    "pairs", "ipairs", "next", "tostring", "tonumber", "type", "math", "table", "string",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Running the script body (top-level code) after loading.
    Load,
    Tick,
    Draw,
    /// Inside `httpReply`.
    HttpReply,
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    /// `debug.log` output from the script.
    Script,
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub tick: u64,
    pub level: LogLevel,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PropValue {
    Number(f64),
    Bool(bool),
    Text(String),
}

impl PropValue {
    /// Parse a CLI-style value: `true`/`false` become bools, numbers become numbers, everything
    /// else is text.
    pub fn guess(s: &str) -> Self {
        match s {
            "true" => PropValue::Bool(true),
            "false" => PropValue::Bool(false),
            _ => s
                .trim()
                .parse::<f64>()
                .map(PropValue::Number)
                .unwrap_or_else(|_| PropValue::Text(s.to_owned())),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Allow real HTTP GET requests to 127.0.0.1. Off by default.
    pub allow_http: bool,
    pub timeout: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            allow_http: false,
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

/// State shared between the simulator and the Lua API closures.
pub(crate) struct State {
    pub inputs: Composite,
    pub outputs: Composite,
    pub properties: Vec<(String, PropValue)>,
    pub phase: Phase,
    pub color: Rgba,
    pub map_colors: MapColors,
    pub frame: Vec<DrawCall>,
    pub screen_w: u32,
    pub screen_h: u32,
    pub log: Vec<LogEntry>,
    warned: HashSet<String>,
    pub http_queue: VecDeque<HttpRequest>,
    pub tick: u64,
    deadline: Option<Instant>,
    timeout_ms: u128,
}

impl State {
    fn new() -> Self {
        Self {
            inputs: Composite::default(),
            outputs: Composite::default(),
            properties: Vec::new(),
            phase: Phase::Idle,
            color: Rgba::WHITE,
            map_colors: MapColors::default(),
            frame: Vec::new(),
            screen_w: 0,
            screen_h: 0,
            log: Vec::new(),
            warned: HashSet::new(),
            http_queue: VecDeque::new(),
            tick: 0,
            deadline: None,
            timeout_ms: 0,
        }
    }

    pub fn log(&mut self, level: LogLevel, text: impl Into<String>) {
        let tick = self.tick;
        self.log.push(LogEntry {
            tick,
            level,
            text: text.into(),
        });
    }

    /// Log a warning only the first time `key` is seen.
    pub fn warn_once(&mut self, key: &str, text: impl FnOnce() -> String) {
        if self.warned.insert(key.to_owned()) {
            let t = text();
            self.log(LogLevel::Warning, t);
        }
    }

    pub fn property(&self, label: &str) -> Option<&PropValue> {
        self.properties
            .iter()
            .find(|(k, _)| k == label)
            .map(|(_, v)| v)
    }
}

pub struct Simulator {
    lua: Lua,
    state: Rc<RefCell<State>>,
    http: HttpClient,
    pub config: Config,
    loaded: bool,
}

impl Simulator {
    pub fn new(config: Config) -> LuaResult<Self> {
        let lua = Lua::new_with(
            LuaStdLib::MATH | LuaStdLib::STRING | LuaStdLib::TABLE,
            LuaOptions::default(),
        )?;
        // Scripts cannot exhaust the host's memory (e.g. string.rep("x", 1e12)).
        lua.set_memory_limit(256 * 1024 * 1024)?;
        let state = Rc::new(RefCell::new(State::new()));
        api::sandbox(&lua)?;
        api::register(&lua, &state)?;

        // Execution time limit.
        let hook_state = state.clone();
        lua.set_hook(
            LuaHookTriggers::new().every_nth_instruction(1000),
            move |_lua, _debug| {
                let (deadline, limit) = hook_state
                    .try_borrow()
                    .map(|s| (s.deadline, s.timeout_ms))
                    .unwrap_or((None, 0));
                match deadline {
                    Some(d) if Instant::now() > d => Err(LuaError::runtime(tr_args(
                        "error-timeout",
                        &[("ms", limit.to_string())],
                    ))),
                    _ => Ok(LuaVmState::Continue),
                }
            },
        )?;

        Ok(Self {
            lua,
            state,
            http: HttpClient::default(),
            config,
            loaded: false,
        })
    }

    /// Compile and run the script's top level. Properties should be set before this, since
    /// scripts often read them at load time.
    pub fn load(&mut self, source: &str, chunk_name: &str) -> Result<(), String> {
        if source.chars().count() > CHAR_LIMIT {
            let n = source.chars().count();
            self.state.borrow_mut().log(
                LogLevel::Warning,
                tr_args(
                    "warn-char-limit",
                    &[("count", n.to_string()), ("limit", CHAR_LIMIT.to_string())],
                ),
            );
        }
        let chunk = self.lua.load(source).set_name(format!("@{chunk_name}"));
        let result = self.run(Phase::Load, |_| chunk.exec());
        self.loaded = result.is_ok();
        result
    }

    fn run<R>(&mut self, phase: Phase, f: impl FnOnce(&Lua) -> LuaResult<R>) -> Result<R, String> {
        {
            let mut s = self.state.borrow_mut();
            s.phase = phase;
            s.deadline = Some(Instant::now() + self.config.timeout);
            s.timeout_ms = self.config.timeout.as_millis();
        }
        let result = f(&self.lua);
        {
            let mut s = self.state.borrow_mut();
            s.phase = Phase::Idle;
            s.deadline = None;
        }
        result.map_err(|e| {
            let msg = e.to_string();
            self.state.borrow_mut().log(LogLevel::Error, msg.clone());
            msg
        })
    }

    fn global_fn(&self, name: &str) -> Option<LuaFunction> {
        self.lua
            .globals()
            .get::<Option<LuaFunction>>(name)
            .ok()
            .flatten()
    }

    /// Run one logic tick: deliver HTTP replies, call `onTick`, then send at most one queued
    /// HTTP request (the game sends one request per tick and queues the rest).
    pub fn tick(&mut self) -> Result<(), String> {
        self.state.borrow_mut().tick += 1;

        for reply in self.http.poll() {
            if let Some(f) = self.global_fn("httpReply") {
                // Hand the port back as an integer when it is one (8080, not 8080.0).
                let p = reply.port;
                let port = if p.fract() == 0.0 && p.abs() < 1e15 {
                    LuaValue::Integer(p as i64)
                } else {
                    LuaValue::Number(p)
                };
                self.run(Phase::HttpReply, |_| {
                    f.call::<()>((port, reply.request.clone(), reply.body.clone()))
                })?;
            }
        }

        if let Some(f) = self.global_fn("onTick") {
            self.run(Phase::Tick, |_| f.call::<()>(()))?;
        }

        let next = self.state.borrow_mut().http_queue.pop_front();
        if let Some(req) = next {
            if !self.config.allow_http {
                self.state.borrow_mut().warn_once("http-disabled", || {
                    tr_args(
                        "warn-http-disabled",
                        &[("port", req.port.to_string()), ("path", req.path.clone())],
                    )
                });
            }
            self.http.send(req, self.config.allow_http);
        }
        Ok(())
    }

    /// Call `onDraw` for a monitor of the given size and return the recorded draw calls.
    /// Each frame starts black with a white draw colour.
    pub fn draw(&mut self, width: u32, height: u32) -> Result<Vec<DrawCall>, String> {
        {
            let mut s = self.state.borrow_mut();
            s.frame.clear();
            s.color = Rgba::WHITE;
            s.screen_w = width;
            s.screen_h = height;
        }
        if let Some(f) = self.global_fn("onDraw") {
            self.run(Phase::Draw, |_| f.call::<()>(()))?;
        }
        Ok(std::mem::take(&mut self.state.borrow_mut().frame))
    }

    /// Read a numeric global from the script (handy for tests and tools).
    pub fn global_number(&self, name: &str) -> Option<f64> {
        match self.lua.globals().get::<LuaValue>(name).ok()? {
            LuaValue::Integer(i) => Some(i as f64),
            LuaValue::Number(n) => Some(n),
            _ => None,
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn has_on_draw(&self) -> bool {
        self.global_fn("onDraw").is_some()
    }

    pub fn tick_count(&self) -> u64 {
        self.state.borrow().tick
    }

    pub fn inputs(&self) -> Composite {
        self.state.borrow().inputs.clone()
    }

    pub fn set_inputs(&mut self, c: &Composite) {
        self.state.borrow_mut().inputs = c.clone();
    }

    pub fn with_inputs<R>(&mut self, f: impl FnOnce(&mut Composite) -> R) -> R {
        f(&mut self.state.borrow_mut().inputs)
    }

    pub fn outputs(&self) -> Composite {
        self.state.borrow().outputs.clone()
    }

    pub fn set_properties(&mut self, props: Vec<(String, PropValue)>) {
        self.state.borrow_mut().properties = props;
    }

    pub fn set_property(&mut self, name: &str, value: PropValue) {
        let mut s = self.state.borrow_mut();
        match s.properties.iter_mut().find(|(k, _)| k == name) {
            Some(slot) => slot.1 = value,
            None => s.properties.push((name.to_owned(), value)),
        }
    }

    pub fn take_log(&mut self) -> Vec<LogEntry> {
        std::mem::take(&mut self.state.borrow_mut().log)
    }

    pub fn pending_http(&self) -> usize {
        self.state.borrow().http_queue.len()
    }
}

#[cfg(test)]
mod tests;
