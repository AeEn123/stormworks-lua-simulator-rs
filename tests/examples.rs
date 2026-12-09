//! Run the bundled example scripts headlessly and check they behave.

use stormworks_lua_simulator_rs::headless::{RunOptions, run_source};
use stormworks_lua_simulator_rs::screen::MonitorSize;
use stormworks_lua_simulator_rs::sim::{Composite, LogLevel, PropValue};

fn example(name: &str) -> String {
    std::fs::read_to_string(format!("{}/examples/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn no_errors_or_warnings(r: &stormworks_lua_simulator_rs::headless::Report) {
    assert!(r.error.is_none(), "{:?}", r.error);
    let bad: Vec<_> = r
        .log
        .iter()
        .filter(|l| matches!(l.level, LogLevel::Error | LogLevel::Warning))
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn gauge() {
    let mut inputs = Composite::default();
    inputs.numbers[0] = 120.0;
    let opts = RunOptions {
        ticks: 5,
        inputs,
        properties: vec![
            ("Gauge Min".into(), PropValue::Number(0.0)),
            ("Gauge Max".into(), PropValue::Number(100.0)),
            ("Gauge Label".into(), PropValue::Text("RPS".into())),
        ],
        ..Default::default()
    };
    let r = run_source(&example("gauge.lua"), "gauge.lua", &opts, |_| {});
    no_errors_or_warnings(&r);
    assert!(r.outputs.bools[0], "over-range alarm should be on");
    let frame = r.last_frame.unwrap();
    assert_eq!((frame.width, frame.height), (64, 64));
}

#[test]
fn touch_button_toggles_on_press() {
    let opts = RunOptions {
        ticks: 3,
        monitor: MonitorSize::new(2, 1),
        touch: Some((30.0, 16.0)),
        ..Default::default()
    };
    let r = run_source(
        &example("touch_button.lua"),
        "touch_button.lua",
        &opts,
        |_| {},
    );
    no_errors_or_warnings(&r);
    // Held for 3 ticks = one press.
    assert!(r.outputs.bools[0]);
    assert_eq!(r.outputs.numbers[0], 1.0);

    // Touching outside the button does nothing.
    let opts = RunOptions {
        touch: Some((1.0, 1.0)),
        ..opts
    };
    let r = run_source(
        &example("touch_button.lua"),
        "touch_button.lua",
        &opts,
        |_| {},
    );
    assert!(!r.outputs.bools[0]);
}

#[test]
fn map_waypoint_uses_properties_and_map() {
    let opts = RunOptions {
        ticks: 2,
        monitor: MonitorSize::new(3, 2),
        touch: Some((96.0, 32.0)),
        properties: vec![
            ("Zoom".into(), PropValue::Number(1.0)),
            ("Show Waypoint Line".into(), PropValue::Bool(true)),
            ("Title".into(), PropValue::Text("NAV".into())),
        ],
        ..Default::default()
    };
    let r = run_source(
        &example("map_waypoint.lua"),
        "map_waypoint.lua",
        &opts,
        |_| {},
    );
    no_errors_or_warnings(&r);
    // Touch at the right edge of a 96 px screen with 1 km zoom = 500 m east of the vehicle.
    assert!(
        (r.outputs.numbers[0] - 500.0).abs() < 1e-6,
        "{}",
        r.outputs.numbers[0]
    );
}

#[test]
fn http_counter_without_server() {
    let opts = RunOptions {
        ticks: 30,
        ..Default::default()
    };
    let r = run_source(
        &example("http_counter.lua"),
        "http_counter.lua",
        &opts,
        |_| {},
    );
    assert!(r.error.is_none(), "{:?}", r.error);
    // HTTP is off by default, so the reply is the game's "no server" message.
    assert!(
        r.log.iter().any(
            |l| l.level == LogLevel::Script && l.text.contains("connect(): Connection refused")
        ),
        "{:?}",
        r.log
    );
}
