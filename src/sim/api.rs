//! Lua side of the simulator: the sandbox and the Stormworks API tables.
//!
//! Argument handling follows LifeBoatAPI's simulator where the game's behaviour is unknown:
//! missing arguments make draw calls a no-op, non-numbers become 0 and NaN/infinite values
//! skip the call.

use std::cell::RefCell;
use std::rc::Rc;

use mlua::prelude::*;

use super::http::HttpRequest;
use super::{ALLOWED_GLOBALS, LogLevel, Phase, PropValue, State};
use crate::locale::tr_args;
use crate::screen::{DrawCall, Rgba, Shape, map};

type St = Rc<RefCell<State>>;

/// Lua 5.3 compatibility functions that are not part of the plain 5.3 library.
/// `math.atan2` is confirmed missing in Stormworks (fandom wiki); the others are removed so the
/// simulator matches a standard Lua 5.3 build.
const REMOVED_MATH: [&str; 8] = [
    "atan2", "pow", "cosh", "sinh", "tanh", "frexp", "ldexp", "log10",
];

pub fn sandbox(lua: &Lua) -> LuaResult<()> {
    let g = lua.globals();
    let mut keys = Vec::new();
    for pair in g.pairs::<LuaValue, LuaValue>() {
        keys.push(pair?.0);
    }
    for k in keys {
        let keep =
            matches!(&k, LuaValue::String(s) if ALLOWED_GLOBALS.contains(&&*s.to_string_lossy()));
        if !keep {
            g.raw_set(k, LuaNil)?;
        }
    }
    let math: LuaTable = g.get("math")?;
    for f in REMOVED_MATH {
        math.raw_set(f, LuaNil)?;
    }
    let table: LuaTable = g.get("table")?;
    table.raw_set("maxn", LuaNil)?;
    Ok(())
}

/// Lua-style number coercion (numbers and numeric strings).
pub fn num(v: &LuaValue) -> Option<f64> {
    match v {
        LuaValue::Integer(i) => Some(*i as f64),
        LuaValue::Number(n) => Some(*n),
        LuaValue::String(s) => s.to_str().ok()?.trim().parse().ok(),
        _ => None,
    }
}

fn truthy(v: &LuaValue) -> bool {
    !matches!(v, LuaValue::Nil | LuaValue::Boolean(false))
}

/// `count` numeric arguments, or `None` if too few were passed or any is NaN/infinite.
fn nums(args: &LuaMultiValue, count: usize, defaults: &[f64]) -> Option<Vec<f64>> {
    let required = count - defaults.len();
    if args.len() < required {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let default = if i >= required {
            defaults[i - required]
        } else {
            0.0
        };
        let v = args.get(i).and_then(num).unwrap_or(default);
        if !v.is_finite() {
            return None;
        }
        out.push(v);
    }
    Some(out)
}

fn arg(args: &LuaMultiValue, i: usize) -> LuaValue {
    args.get(i).cloned().unwrap_or(LuaNil)
}

/// Wrap colour components into 0-255 like LifeBoatAPI does (`c % 256`).
fn color_from(v: &[f64], alpha_given: bool) -> Rgba {
    let w = |c: f64| c.rem_euclid(256.0);
    Rgba::new(
        w(v[0]),
        w(v[1]),
        w(v[2]),
        if alpha_given { w(v[3]) } else { 255.0 },
    )
}

fn in_draw(st: &St, func: &str) -> bool {
    let mut s = st.borrow_mut();
    if s.phase == Phase::Draw {
        return true;
    }
    s.warn_once(&format!("screen-outside-draw:{func}"), || {
        tr_args("warn-screen-outside-draw", &[("func", func.to_owned())])
    });
    false
}

fn record(st: &St, func: &str, shape: Shape) {
    if in_draw(st, func) {
        let mut s = st.borrow_mut();
        let color = s.color;
        s.frame.push(DrawCall { color, shape });
    }
}

pub fn register(lua: &Lua, st: &St) -> LuaResult<()> {
    let g = lua.globals();
    let tostring: LuaFunction = g.get("tostring")?;

    // ---- input / output ----
    let input = lua.create_table()?;
    let s = st.clone();
    input.set(
        "getNumber",
        lua.create_function(move |_, index: LuaValue| {
            io_read_check(&s, "input.getNumber");
            Ok(num(&index)
                .map(|i| s.borrow().inputs.get_number(i))
                .unwrap_or(0.0))
        })?,
    )?;
    let s = st.clone();
    input.set(
        "getBool",
        lua.create_function(move |_, index: LuaValue| {
            io_read_check(&s, "input.getBool");
            Ok(num(&index)
                .map(|i| s.borrow().inputs.get_bool(i))
                .unwrap_or(false))
        })?,
    )?;
    g.set("input", input)?;

    let output = lua.create_table()?;
    let s = st.clone();
    output.set(
        "setNumber",
        lua.create_function(move |_, (index, value): (LuaValue, LuaValue)| {
            if io_write_allowed(&s, "output.setNumber") {
                let ok = num(&index).map(|i| {
                    s.borrow_mut()
                        .outputs
                        .set_number(i, num(&value).unwrap_or(0.0))
                });
                if ok != Some(true) {
                    bad_channel(&s, "output.setNumber", &index);
                }
            }
            Ok(())
        })?,
    )?;
    let s = st.clone();
    output.set(
        "setBool",
        lua.create_function(move |_, (index, value): (LuaValue, LuaValue)| {
            if io_write_allowed(&s, "output.setBool") {
                let ok = num(&index).map(|i| s.borrow_mut().outputs.set_bool(i, truthy(&value)));
                if ok != Some(true) {
                    bad_channel(&s, "output.setBool", &index);
                }
            }
            Ok(())
        })?,
    )?;
    g.set("output", output)?;

    // ---- property ----
    let property = lua.create_table()?;
    let s = st.clone();
    property.set(
        "getNumber",
        lua.create_function(move |_, label: LuaValue| {
            let label = label_str(&label);
            let v = s.borrow().property(&label).cloned();
            Ok(match v {
                Some(PropValue::Number(n)) => n,
                Some(PropValue::Text(t)) => t.trim().parse().unwrap_or(0.0),
                Some(PropValue::Bool(b)) => b as u8 as f64,
                None => {
                    missing_property(&s, "getNumber", &label);
                    0.0
                }
            })
        })?,
    )?;
    let s = st.clone();
    property.set(
        "getBool",
        lua.create_function(move |_, label: LuaValue| {
            let label = label_str(&label);
            let v = s.borrow().property(&label).cloned();
            Ok(match v {
                Some(PropValue::Bool(b)) => b,
                Some(PropValue::Number(n)) => n != 0.0,
                Some(PropValue::Text(t)) => t == "true",
                None => {
                    missing_property(&s, "getBool", &label);
                    false
                }
            })
        })?,
    )?;
    let s = st.clone();
    property.set(
        "getText",
        lua.create_function(move |_, label: LuaValue| {
            let label = label_str(&label);
            let v = s.borrow().property(&label).cloned();
            Ok(match v {
                Some(PropValue::Text(t)) => t,
                Some(PropValue::Number(n)) => n.to_string(),
                Some(PropValue::Bool(b)) => b.to_string(),
                None => {
                    missing_property(&s, "getText", &label);
                    String::new()
                }
            })
        })?,
    )?;
    g.set("property", property)?;

    // ---- screen ----
    let screen = lua.create_table()?;

    let s = st.clone();
    screen.set(
        "setColor",
        lua.create_function(move |_, args: LuaMultiValue| {
            if in_draw(&s, "setColor")
                && let Some(v) = nums(&args, 4, &[255.0])
            {
                s.borrow_mut().color = color_from(&v, args.len() >= 4);
            }
            Ok(())
        })?,
    )?;

    type MapSetter = fn(&mut crate::screen::MapColors) -> &mut Rgba;
    let map_setters: [(&str, MapSetter); 8] = [
        ("setMapColorOcean", |m| &mut m.ocean),
        ("setMapColorShallows", |m| &mut m.shallows),
        ("setMapColorLand", |m| &mut m.land),
        ("setMapColorGrass", |m| &mut m.grass),
        ("setMapColorSand", |m| &mut m.sand),
        ("setMapColorSnow", |m| &mut m.snow),
        ("setMapColorRock", |m| &mut m.rock),
        ("setMapColorGravel", |m| &mut m.gravel),
    ];
    for (name, field) in map_setters {
        let s = st.clone();
        screen.set(
            name,
            lua.create_function(move |_, args: LuaMultiValue| {
                if in_draw(&s, name)
                    && let Some(v) = nums(&args, 4, &[255.0])
                {
                    *field(&mut s.borrow_mut().map_colors) = color_from(&v, args.len() >= 4);
                }
                Ok(())
            })?,
        )?;
    }

    let s = st.clone();
    screen.set(
        "drawClear",
        lua.create_function(move |_, ()| {
            record(&s, "drawClear", Shape::Clear);
            Ok(())
        })?,
    )?;

    let s = st.clone();
    screen.set(
        "drawLine",
        lua.create_function(move |_, args: LuaMultiValue| {
            if let Some(v) = nums(&args, 4, &[]) {
                record(
                    &s,
                    "drawLine",
                    Shape::Line {
                        x1: v[0],
                        y1: v[1],
                        x2: v[2],
                        y2: v[3],
                    },
                );
            }
            Ok(())
        })?,
    )?;

    for (name, filled) in [("drawRect", false), ("drawRectF", true)] {
        let s = st.clone();
        screen.set(
            name,
            lua.create_function(move |_, args: LuaMultiValue| {
                if let Some(v) = nums(&args, 4, &[]) {
                    record(
                        &s,
                        name,
                        Shape::Rect {
                            x: v[0],
                            y: v[1],
                            w: v[2],
                            h: v[3],
                            filled,
                        },
                    );
                }
                Ok(())
            })?,
        )?;
    }

    for (name, filled) in [("drawCircle", false), ("drawCircleF", true)] {
        let s = st.clone();
        screen.set(
            name,
            lua.create_function(move |_, args: LuaMultiValue| {
                if let Some(v) = nums(&args, 3, &[]) {
                    record(
                        &s,
                        name,
                        Shape::Circle {
                            x: v[0],
                            y: v[1],
                            r: v[2],
                            filled,
                        },
                    );
                }
                Ok(())
            })?,
        )?;
    }

    for (name, filled) in [("drawTriangle", false), ("drawTriangleF", true)] {
        let s = st.clone();
        screen.set(
            name,
            lua.create_function(move |_, args: LuaMultiValue| {
                if let Some(v) = nums(&args, 6, &[]) {
                    record(
                        &s,
                        name,
                        Shape::Triangle {
                            x1: v[0],
                            y1: v[1],
                            x2: v[2],
                            y2: v[3],
                            x3: v[4],
                            y3: v[5],
                            filled,
                        },
                    );
                }
                Ok(())
            })?,
        )?;
    }

    let s = st.clone();
    let ts = tostring.clone();
    screen.set(
        "drawText",
        lua.create_function(move |_, args: LuaMultiValue| {
            if args.len() >= 3
                && let Some(v) = nums(&args, 2, &[])
            {
                let text: String = ts.call(arg(&args, 2))?;
                record(
                    &s,
                    "drawText",
                    Shape::Text {
                        x: v[0],
                        y: v[1],
                        text,
                    },
                );
            }
            Ok(())
        })?,
    )?;

    let s = st.clone();
    let ts = tostring.clone();
    screen.set(
        "drawTextBox",
        lua.create_function(move |_, args: LuaMultiValue| {
            if args.len() < 5 {
                return Ok(());
            }
            let Some(v) = nums(&args, 4, &[]) else {
                return Ok(());
            };
            let text: String = ts.call(arg(&args, 4))?;
            let h_align = args.get(5).and_then(num).unwrap_or(-1.0);
            let v_align = args.get(6).and_then(num).unwrap_or(-1.0);
            if !h_align.is_finite() || !v_align.is_finite() {
                return Ok(());
            }
            record(
                &s,
                "drawTextBox",
                Shape::TextBox {
                    x: v[0],
                    y: v[1],
                    w: v[2],
                    h: v[3],
                    text,
                    h_align,
                    v_align,
                },
            );
            Ok(())
        })?,
    )?;

    let s = st.clone();
    screen.set(
        "drawMap",
        lua.create_function(move |_, args: LuaMultiValue| {
            if let Some(v) = nums(&args, 3, &[]) {
                let colors = s.borrow().map_colors;
                record(
                    &s,
                    "drawMap",
                    Shape::Map {
                        x: v[0],
                        y: v[1],
                        zoom: v[2].clamp(map::ZOOM_MIN, map::ZOOM_MAX),
                        colors,
                    },
                );
            }
            Ok(())
        })?,
    )?;

    let s = st.clone();
    screen.set(
        "getWidth",
        lua.create_function(move |_, ()| {
            Ok(if in_draw(&s, "getWidth") {
                s.borrow().screen_w
            } else {
                0
            })
        })?,
    )?;
    let s = st.clone();
    screen.set(
        "getHeight",
        lua.create_function(move |_, ()| {
            Ok(if in_draw(&s, "getHeight") {
                s.borrow().screen_h
            } else {
                0
            })
        })?,
    )?;
    g.set("screen", screen)?;

    // ---- map ----
    let map_t = lua.create_table()?;
    map_t.set(
        "screenToMap",
        lua.create_function(|_, args: LuaMultiValue| {
            Ok(match nums(&args, 7, &[]) {
                Some(v) if v[3] != 0.0 => {
                    let (x, y) = map::screen_to_map(v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
                    (Some(x), Some(y))
                }
                _ => (None, None),
            })
        })?,
    )?;
    map_t.set(
        "mapToScreen",
        lua.create_function(|_, args: LuaMultiValue| {
            Ok(match nums(&args, 7, &[]) {
                Some(v) if v[3] != 0.0 => {
                    let (x, y) = map::map_to_screen(v[0], v[1], v[2], v[3], v[4], v[5], v[6]);
                    (Some(x), Some(y))
                }
                _ => (None, None),
            })
        })?,
    )?;
    g.set("map", map_t)?;

    // ---- async ----
    let async_t = lua.create_table()?;
    let s = st.clone();
    let ts = tostring.clone();
    async_t.set(
        "httpGet",
        lua.create_function(move |_, (port, url): (LuaValue, LuaValue)| {
            let path: String = ts.call(url)?;
            let port = num(&port).unwrap_or(0.0);
            let mut st = s.borrow_mut();
            if !path.starts_with('/') {
                st.warn_once("http-slash", || {
                    tr_args("warn-http-slash", &[("path", path.clone())])
                });
            }
            st.http_queue.push_back(HttpRequest { port, path });
            Ok(())
        })?,
    )?;
    g.set("async", async_t)?;

    // ---- debug ----
    let debug = lua.create_table()?;
    let s = st.clone();
    let ts = tostring.clone();
    debug.set(
        "log",
        lua.create_function(move |_, args: LuaMultiValue| {
            let mut parts = Vec::with_capacity(args.len());
            for a in args {
                parts.push(ts.call::<String>(a)?);
            }
            s.borrow_mut().log(LogLevel::Script, parts.join("\t"));
            Ok(())
        })?,
    )?;
    g.set("debug", debug)?;

    Ok(())
}

fn label_str(v: &LuaValue) -> String {
    match v {
        LuaValue::String(s) => s.to_string_lossy(),
        LuaValue::Integer(i) => i.to_string(),
        LuaValue::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn io_read_check(st: &St, func: &str) {
    let mut s = st.borrow_mut();
    if s.phase == Phase::Draw {
        s.warn_once(&format!("io-in-draw:{func}"), || {
            tr_args("warn-io-read-in-draw", &[("func", func.to_owned())])
        });
    }
}

fn io_write_allowed(st: &St, func: &str) -> bool {
    let mut s = st.borrow_mut();
    if s.phase == Phase::Draw {
        s.warn_once(&format!("io-in-draw:{func}"), || {
            tr_args("warn-io-write-in-draw", &[("func", func.to_owned())])
        });
        return false;
    }
    true
}

fn bad_channel(st: &St, func: &str, index: &LuaValue) {
    let shown = match index {
        LuaValue::Integer(i) => i.to_string(),
        LuaValue::Number(n) => n.to_string(),
        LuaValue::String(s) => format!("\"{}\"", s.to_string_lossy()),
        other => other.type_name().to_owned(),
    };
    st.borrow_mut()
        .warn_once(&format!("bad-channel:{func}:{shown}"), || {
            tr_args(
                "warn-bad-channel",
                &[("func", func.to_owned()), ("index", shown.clone())],
            )
        });
}

fn missing_property(st: &St, func: &str, label: &str) {
    st.borrow_mut().warn_once(&format!("prop:{label}"), || {
        tr_args(
            "warn-missing-property",
            &[("func", func.to_owned()), ("label", label.to_owned())],
        )
    });
}
