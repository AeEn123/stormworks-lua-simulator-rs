use super::*;
use crate::screen::{Shape, raster};

fn sim(src: &str) -> Simulator {
    let mut s = Simulator::new(Config::default()).unwrap();
    s.load(src, "test.lua").unwrap();
    s
}

fn eval_bool(s: &mut Simulator, expr: &str) -> bool {
    s.lua.load(format!("return {expr}")).eval::<bool>().unwrap()
}

#[test]
fn stdlib_sandbox_matches_game() {
    let mut s = sim("");
    for g in ALLOWED_GLOBALS {
        assert!(
            eval_bool(&mut s, &format!("{g} ~= nil")),
            "{g} should exist"
        );
    }
    for g in [
        "print",
        "require",
        "load",
        "loadstring",
        "dofile",
        "loadfile",
        "io",
        "os",
        "coroutine",
        "utf8",
        "package",
        "_G",
        "setmetatable",
        "getmetatable",
        "pcall",
        "xpcall",
        "error",
        "select",
        "rawget",
        "rawset",
        "rawequal",
        "rawlen",
        "collectgarbage",
        "assert",
        "_VERSION",
        "unpack",
    ] {
        assert!(
            eval_bool(&mut s, &format!("{g} == nil")),
            "{g} should not exist"
        );
    }
    // Stormworks API tables exist
    for g in [
        "input", "output", "property", "screen", "map", "async", "debug",
    ] {
        assert!(eval_bool(&mut s, &format!("type({g}) == 'table'")), "{g}");
    }
    assert!(eval_bool(
        &mut s,
        "debug.getinfo == nil and debug.sethook == nil"
    ));
    assert!(eval_bool(
        &mut s,
        "math.atan2 == nil and math.atan(1, 1) > 0.78"
    ));
    assert!(eval_bool(
        &mut s,
        "table.maxn == nil and table.unpack ~= nil"
    ));
    assert!(eval_bool(
        &mut s,
        "('abc'):upper() == 'ABC' and string.format('%d', 3) == '3'"
    ));
    assert!(eval_bool(
        &mut s,
        "math.floor(3.7) == 3 and math.type(1) == 'integer'"
    ));
}

#[test]
fn io_channels_and_bounds() {
    let mut s = sim(r#"
        function onTick()
            output.setNumber(1, input.getNumber(1) * 2)
            output.setNumber(32, 32)
            output.setNumber(33, 1)   -- ignored
            output.setNumber(0, 1)    -- ignored
            output.setNumber(-5, 1)   -- ignored
            output.setNumber("2", 9)  -- numeric string channel
            output.setBool(32, true)
            output.setBool(1, input.getBool(1))
            output.setBool(2, 1)      -- truthy
            output.setNumber(3, input.getNumber(99) + input.getNumber(nil))
            output.setNumber(4, nil)
            output.setNumber(nil, 4)
        end
    "#);
    s.with_inputs(|i| {
        i.numbers[0] = 21.0;
        i.bools[0] = true;
    });
    s.tick().unwrap();
    let o = s.outputs();
    assert_eq!(o.numbers[0], 42.0);
    assert_eq!(o.numbers[1], 9.0);
    assert_eq!(o.numbers[2], 0.0);
    assert_eq!(o.numbers[31], 32.0);
    assert!(o.bools[31] && o.bools[0] && o.bools[1]);
    let log = s.take_log();
    assert!(
        log.iter()
            .any(|l| l.level == LogLevel::Warning && l.text.contains("33"))
    );
}

#[test]
fn outputs_persist_between_ticks() {
    let mut s =
        sim("t = 0 function onTick() t = t + 1 if t == 1 then output.setNumber(5, 3) end end");
    s.tick().unwrap();
    s.tick().unwrap();
    assert_eq!(s.outputs().numbers[4], 3.0);
}

#[test]
fn input_values_are_floats() {
    let mut s =
        sim("function onTick() output.setBool(1, math.type(input.getNumber(1)) == 'float') end");
    s.tick().unwrap();
    assert!(s.outputs().bools[0]);
}

#[test]
fn screen_calls_are_recorded() {
    let mut s = sim(r#"
        function onDraw()
            screen.setColor(255, 0, 0)
            screen.drawRectF(1, 2, 3, 4)
            screen.setColor(0, 255, 0, 128)
            screen.drawLine(0, 0, screen.getWidth(), screen.getHeight())
            screen.drawText(1, 1, 12)
            screen.drawTextBox(0, 0, 10, 10, "hi")
            screen.drawCircle(1, 2)         -- too few args: ignored
            screen.drawCircleF(5, 5, 0/0)   -- NaN: ignored
            screen.setColor(300, -1, 0)     -- wraps like LifeBoatAPI
            screen.drawClear()
            screen.setMapColorOcean(1, 2, 3)
            screen.drawMap(0, 0, 100)       -- zoom clamped to 50
        end
    "#);
    let frame = s.draw(64, 32).unwrap();
    let red = Rgba::new(255.0, 0.0, 0.0, 255.0);
    let green = Rgba::new(0.0, 255.0, 0.0, 128.0);
    assert_eq!(frame.len(), 6);
    assert_eq!(
        frame[0],
        DrawCall {
            color: red,
            shape: Shape::Rect {
                x: 1.0,
                y: 2.0,
                w: 3.0,
                h: 4.0,
                filled: true
            }
        }
    );
    assert_eq!(
        frame[1],
        DrawCall {
            color: green,
            shape: Shape::Line {
                x1: 0.0,
                y1: 0.0,
                x2: 64.0,
                y2: 32.0
            }
        }
    );
    assert_eq!(
        frame[2].shape,
        Shape::Text {
            x: 1.0,
            y: 1.0,
            text: "12".into()
        }
    );
    assert_eq!(
        frame[3].shape,
        Shape::TextBox {
            x: 0.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
            text: "hi".into(),
            h_align: -1.0,
            v_align: -1.0
        }
    );
    assert_eq!(
        frame[4],
        DrawCall {
            color: Rgba::new(44.0, 255.0, 0.0, 255.0),
            shape: Shape::Clear
        }
    );
    match &frame[5].shape {
        Shape::Map { zoom, colors, .. } => {
            assert_eq!(*zoom, 50.0);
            assert_eq!(colors.ocean, Rgba::new(1.0, 2.0, 3.0, 255.0));
        }
        other => panic!("{other:?}"),
    }
    // Colour resets to white at the start of each frame.
    let mut s = sim("function onDraw() screen.drawRectF(0,0,1,1) screen.setColor(1,2,3) end");
    s.draw(32, 32).unwrap();
    assert_eq!(s.draw(32, 32).unwrap()[0].color, Rgba::WHITE);
}

#[test]
fn draw_renders_to_offscreen_buffer() {
    let mut s = sim(r#"
        function onDraw()
            screen.setColor(0, 0, 255)
            screen.drawClear()
            screen.setColor(255, 255, 255)
            screen.drawRectF(0, 0, screen.getWidth() / 2, screen.getHeight())
        end
    "#);
    let frame = s.draw(32, 32).unwrap();
    let cv = raster::render(
        &frame,
        32,
        32,
        raster::RenderOptions {
            color_correction: false,
        },
    );
    assert_eq!(cv.get(0, 0), [255, 255, 255]);
    assert_eq!(cv.get(15, 31), [255, 255, 255]);
    assert_eq!(cv.get(16, 0), [0, 0, 255]);
    assert_eq!(cv.get(31, 31), [0, 0, 255]);
}

#[test]
fn phase_rules() {
    let mut s = sim(r#"
        function onTick()
            screen.drawRectF(0, 0, 5, 5)   -- no effect in onTick
            w = screen.getWidth()
        end
        function onDraw()
            output.setNumber(1, 5)         -- no effect in onDraw
            screen.drawRectF(0, 0, 1, 1)
        end
    "#);
    s.tick().unwrap();
    let frame = s.draw(32, 32).unwrap();
    assert_eq!(frame.len(), 1);
    assert_eq!(s.outputs().numbers[0], 0.0);
    assert!(eval_bool(&mut s, "w == 0"));
    let log = s.take_log();
    assert!(
        log.iter()
            .any(|l| l.text.contains("screen.drawRectF called outside onDraw"))
    );
    assert!(
        log.iter()
            .any(|l| l.text.contains("output.setNumber called in onDraw"))
    );
}

#[test]
fn properties() {
    let mut s = Simulator::new(Config::default()).unwrap();
    s.set_properties(vec![
        ("Max Speed".into(), PropValue::Number(12.5)),
        ("Enabled".into(), PropValue::Bool(true)),
        ("Name".into(), PropValue::Text("Boat".into())),
    ]);
    s.load(
        r#"
        speed = property.getNumber("Max Speed")
        function onTick()
            output.setNumber(1, property.getNumber("Max Speed"))
            output.setBool(1, property.getBool("Enabled"))
            output.setNumber(2, #property.getText("Name"))
            output.setNumber(3, property.getNumber("max speed"))  -- case-sensitive: missing
            output.setBool(2, property.getBool("nope"))
        end
    "#,
        "p.lua",
    )
    .unwrap();
    s.tick().unwrap();
    let o = s.outputs();
    assert_eq!(o.numbers[0], 12.5);
    assert!(o.bools[0]);
    assert_eq!(o.numbers[1], 4.0);
    assert_eq!(o.numbers[2], 0.0);
    assert!(!o.bools[1]);
    assert!(eval_bool(&mut s, "speed == 12.5"));
    // Live edits are visible on the next tick.
    s.set_property("Max Speed", PropValue::Number(3.0));
    s.tick().unwrap();
    assert_eq!(s.outputs().numbers[0], 3.0);
    assert!(s.take_log().iter().any(|l| l.text.contains("max speed")));
}

#[test]
fn prop_value_guess() {
    assert_eq!(PropValue::guess("1.5"), PropValue::Number(1.5));
    assert_eq!(PropValue::guess("true"), PropValue::Bool(true));
    assert_eq!(PropValue::guess("hello"), PropValue::Text("hello".into()));
}

#[test]
fn errors_are_reported_not_panics() {
    let mut s = Simulator::new(Config::default()).unwrap();
    let err = s.load("function onTick( end", "bad.lua").unwrap_err();
    assert!(err.contains("bad.lua"), "{err}");

    let mut s = sim("function onTick() local x = nil; x.y = 1 end");
    let err = s.tick().unwrap_err();
    assert!(err.contains("attempt to index"), "{err}");
    assert!(s.take_log().iter().any(|l| l.level == LogLevel::Error));

    // print does not exist in Stormworks
    let mut s = sim("function onTick() print('x') end");
    assert!(s.tick().unwrap_err().contains("print"));
}

#[test]
fn infinite_loop_times_out() {
    let mut s = Simulator::new(Config {
        timeout: Duration::from_millis(100),
        ..Config::default()
    })
    .unwrap();
    s.load("function onTick() while true do end end", "loop.lua")
        .unwrap();
    let start = Instant::now();
    let err = s.tick().unwrap_err();
    assert!(err.contains("maximum execution time"), "{err}");
    assert!(start.elapsed() < Duration::from_secs(5));
    // The simulator is still usable afterwards.
    s.load("function onTick() output.setNumber(1, 1) end", "ok.lua")
        .unwrap();
    s.tick().unwrap();
    assert_eq!(s.outputs().numbers[0], 1.0);
}

#[test]
fn memory_is_limited() {
    let mut s = sim(
        "function onTick() local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1000) .. i end end",
    );
    assert!(s.tick().is_err());
}

#[test]
fn debug_log_goes_to_console() {
    let mut s = sim("function onTick() debug.log('hello', 1, true) end");
    s.tick().unwrap();
    let log = s.take_log();
    assert_eq!(
        log,
        vec![LogEntry {
            tick: 1,
            level: LogLevel::Script,
            text: "hello\t1\ttrue".into()
        }]
    );
}

#[test]
fn map_functions() {
    let mut s = sim("");
    assert!(eval_bool(&mut s, "select == nil"));
    let ok = s
        .lua
        .load(
            r#"
        local wx, wy = map.screenToMap(100, 200, 1, 64, 32, 32, 16)
        local px, py = map.mapToScreen(100, 200, 1, 64, 32, 600, 200)
        return wx == 100 and wy == 200 and px == 64 and py == 16
    "#,
        )
        .eval::<bool>()
        .unwrap();
    assert!(ok);
}

fn wait_for_reply(s: &mut Simulator, flag: &str) {
    for _ in 0..200 {
        s.tick().unwrap();
        if eval_bool(s, &format!("{flag} ~= nil")) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no http reply");
}

#[test]
fn http_disabled_replies_connection_refused() {
    let mut s = sim(r#"
        sent = false
        function onTick()
            if not sent then async.httpGet(8080, "/hello") sent = true end
        end
        function httpReply(port, request, response)
            got = port .. " " .. request .. " " .. response
        end
    "#);
    wait_for_reply(&mut s, "got");
    assert!(eval_bool(
        &mut s,
        "got == '8080 /hello connect(): Connection refused'"
    ));
}

#[test]
fn http_one_request_per_tick() {
    let mut s = sim(
        "function onTick() if not done then for i=1,3 do async.httpGet(1, '/' .. i) end done = true end end",
    );
    s.tick().unwrap();
    assert_eq!(s.pending_http(), 2);
    s.tick().unwrap();
    assert_eq!(s.pending_http(), 1);
}

#[test]
fn http_enabled_hits_localhost() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut c, _) = listener.accept().unwrap();
        let mut buf = [0u8; 256];
        let _ = c.read(&mut buf);
        c.write_all(b"HTTP/1.0 200 OK\r\n\r\npong").unwrap();
    });
    let mut s = Simulator::new(Config {
        allow_http: true,
        ..Config::default()
    })
    .unwrap();
    s.load(
        &format!("function onTick() if not sent then async.httpGet({port}, '/ping') sent = true end end function httpReply(p, r, b) got = b end"),
        "h.lua",
    )
    .unwrap();
    wait_for_reply(&mut s, "got");
    assert!(eval_bool(&mut s, "got == 'pong'"));
}
