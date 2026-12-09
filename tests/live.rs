//! Live debugging end to end: the bridge script runs inside a simulator (standing in for the
//! game) and talks to the live server over real HTTP, while a second simulator runs the user's
//! script on the live inputs.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use stormworks_lua_simulator_rs::live::{LiveMode, LiveServer, bridge_script};
use stormworks_lua_simulator_rs::sim::{Config, LogLevel, Simulator};

const USER_SCRIPT: &str = r#"
function onTick()
    output.setNumber(1, input.getNumber(1) * 2)
    output.setNumber(32, input.getNumber(3))
    output.setBool(5, input.getBool(2))
end
"#;

fn game_side(port: u16) -> Simulator {
    let mut game = Simulator::new(Config {
        allow_http: true,
        ..Config::default()
    })
    .unwrap();
    game.load(&bridge_script(port), "live_bridge.lua").unwrap();
    game.with_inputs(|i| {
        i.numbers[0] = 21.0;
        i.numbers[2] = -0.1234567;
        i.bools[1] = true;
    });
    game
}

/// One step of both worlds. Returns once `done` holds or after 10 s.
fn run_until(
    game: &mut Simulator,
    user: &mut Simulator,
    server: &LiveServer,
    mut done: impl FnMut(&Simulator, &LiveServer) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        game.tick().unwrap();
        let status = server.status();
        if status.connected() {
            user.set_inputs(&status.inputs);
        }
        user.tick().unwrap();
        server.set_outputs(&user.outputs());
        if done(game, server) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

#[test]
fn bridge_proxies_io_through_simulator() {
    let server = LiveServer::start(0, LiveMode::Proxy).unwrap();
    let mut game = game_side(server.port());
    let mut user = Simulator::new(Config::default()).unwrap();
    user.load(USER_SCRIPT, "user.lua").unwrap();

    let ok = run_until(&mut game, &mut user, &server, |g, _| {
        let o = g.outputs();
        o.numbers[0] == 42.0 && o.bools[4] && (o.numbers[31] as f32) == -0.1234567f32
    });
    let log: Vec<_> = game
        .take_log()
        .into_iter()
        .filter(|l| l.level != LogLevel::Script)
        .collect();
    assert!(
        ok,
        "bridge outputs never matched: {:?} log {log:?}",
        game.outputs()
    );
    assert!(log.is_empty(), "bridge produced warnings: {log:?}");

    let st = server.status();
    assert!(st.connected());
    assert!(st.received >= 2 && st.malformed == 0, "{st:?}");
    assert_eq!(st.inputs.numbers[0], 21.0);
    // Only one request is ever in flight, so nothing piles up in the game's HTTP queue.
    assert_eq!(game.pending_http(), 0);
    // The bridge reports its measured round trip from the second request on.
    assert!(
        run_until(&mut game, &mut user, &server, |_, s| s
            .status()
            .lag_ticks
            .unwrap_or(0)
            > 0),
        "lag never reported"
    );
}

#[test]
fn observe_mode_sends_no_outputs() {
    let server = LiveServer::start(0, LiveMode::Observe).unwrap();
    let mut game = game_side(server.port());
    let mut user = Simulator::new(Config::default()).unwrap();
    user.load(USER_SCRIPT, "user.lua").unwrap();
    let ok = run_until(&mut game, &mut user, &server, |_, s| {
        s.status().received >= 5
    });
    assert!(ok);
    assert_eq!(server.status().inputs.numbers[0], 21.0);
    let o = game.outputs();
    assert!(o.numbers.iter().all(|v| *v == 0.0) && o.bools.iter().all(|b| !b));
}

#[test]
fn bridge_backs_off_without_server() {
    // Nothing listens on this port: the bridge gets "connect(): Connection refused" and must
    // wait about a second before retrying instead of sending every tick.
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut game = game_side(port);
    for _ in 0..40 {
        game.tick().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    // The bridge's request counter is a global.
    assert_eq!(
        game.global_number("seq"),
        Some(1.0),
        "bridge should not retry within a second"
    );
}

fn raw(port: u16, data: &[u8]) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let _ = s.write_all(data);
    let _ = s.shutdown(std::net::Shutdown::Write);
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

#[test]
fn malformed_requests_do_not_break_the_server() {
    let server = LiveServer::start(0, LiveMode::Proxy).unwrap();
    let p = server.port();
    let huge = format!("GET /sw?n={} HTTP/1.0\r\n\r\n", "1".repeat(20000));
    let cases: Vec<&[u8]> = vec![
        b"GET /sw?b=2 HTTP/1.0\r\n\r\n",
        b"GET /nope HTTP/1.0\r\n\r\n",
        b"POST /sw?s=1 HTTP/1.0\r\n\r\n",
        b"GARBAGE\r\n\r\n",
        b"\xff\xfe\x00\x01\r\n\r\n",
        b"",
        huge.as_bytes(),
    ];
    for c in &cases {
        let reply = raw(p, c);
        assert!(!reply.contains("200 OK"), "{reply}");
    }
    // Still serving.
    let ok = raw(p, b"GET /sw?s=5&l=2&b=1&n=3.5 HTTP/1.0\r\n\r\n");
    assert!(ok.starts_with("HTTP/1.1 200 OK"), "{ok}");
    assert!(ok.ends_with("5;L;;"), "{ok}");
    let st = server.status();
    assert_eq!(st.received, 1);
    assert!(st.malformed >= 5, "{st:?}");
    assert_eq!(st.inputs.numbers[0], 3.5);
    assert!(st.inputs.bools[0]);
    assert_eq!(st.lag_ticks, Some(2));
}

#[test]
fn server_binds_localhost_only() {
    let server = LiveServer::start(0, LiveMode::Proxy).unwrap();
    // Connecting via a non-loopback address must fail (if the machine has one).
    if let Ok(addrs) = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| {
        s.connect("192.0.2.1:9")?;
        s.local_addr()
    }) {
        let ip = addrs.ip();
        if !ip.is_loopback() && !ip.is_unspecified() {
            assert!(
                TcpStream::connect_timeout(&(ip, server.port()).into(), Duration::from_millis(500))
                    .is_err()
            );
        }
    }
}
