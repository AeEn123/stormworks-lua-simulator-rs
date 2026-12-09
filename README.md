# Stormworks Lua Simulator

> [!IMPORTANT]
> This project is not affiliated with Stormworks, Geometa, or its developers.

> [!CAUTION]
> This project is still in development and may contain bugs or inaccuracies.
> See [Accuracy](#accuracy) for what has been checked against the game and what is a best guess.

A simulator for Stormworks microcontroller Lua scripts, written in Rust.
It is designed to be as accurate as possible. If you find inaccuracies, please report them on [GitHub](https://github.com/AeEn123/stormworks-lua-simulator-rs/issues).

![Simulator window running the map example](docs/gui.png)

## Features

- **Monitor**: `onDraw` output rendered pixel by pixel at the real monitor resolutions (1x1, 2x1, 2x2, 3x2, 3x3, 5x3 and 9x5 blocks, 32 px per block), scaled up with nearest-neighbour. Full `screen.*` API, including `drawTextBox` wrapping and alignment, `drawMap` with all eight `setMapColor*` functions, and a 4x5 pixel font.
- **Touch**: tick "Touch" (or pass `--touch-composite`) to wire the monitor's touchscreen composite into the script's inputs, then click the monitor (left click or E = input 1, right click or Q = input 2). It uses the channels documented in the in-game help, so it takes over number inputs 1-6 and on/off inputs 1-2, just like wiring the monitor in-game would.
- **Inputs/outputs**: 32 number + 32 on/off input channels with drag values, sliders and toggles. Live outputs with a 4 second plot per number channel.
- **Properties**: add number, on/off and text properties for `property.getNumber/getBool/getText`. Edits apply on the next tick.
- **Map**: `map.screenToMap` / `map.mapToScreen` and a procedurally generated stand-in map for `screen.drawMap`.
- **HTTP**: `async.httpGet` + `httpReply`, sent to `127.0.0.1` only (like the game). **Off by default**: tick "Allow HTTP to localhost" or pass `--allow-http`. While off, scripts get the same reply as when no server is running.
- **Console**: `debug.log` output, Lua errors with tracebacks, and warnings for things that silently do nothing in-game (drawing in `onTick`, `output.set*` in `onDraw`, bad channels, missing properties).
- **Iterating**: Lua errors stop the script, not the app. Reload button, and auto-reload whenever the script is saved. Pause, single step, and `onDraw` keeps running while paused (like the game).
- **Sandbox**: only the globals the game provides (see below), 1000 ms execution limit per call, memory cap.
- **Live in-game debugging**: a small bridge script in the real game sends its inputs to the simulator, your script runs here on live game data, and its outputs go back to the game. See [Live in-game debugging](#live-in-game-debugging).
- **Headless mode** for tests and CI: run N ticks, print logs and outputs, save the monitor as a PNG.
- All UI text goes through [Fluent](https://projectfluent.org/) (`locales/en-GB.ftl`).

## Usage

Build with a recent stable Rust (Lua 5.3 is compiled in, no system Lua needed):

```sh
cargo run --release -- examples/gauge.lua
```

You can also start it without a script and type a path, or drop a `.lua` file on the window.

Command line options (all optional):

```text
stormworks-lua-simulator-rs [SCRIPT] [OPTIONS]
  --monitor 3x2              monitor size in blocks (or pixels, e.g. 96x64)
  --prop "Gauge Max=100"     property (true/false = on/off, numbers = number, else text), repeatable
  --prop-text "Name=123"     text property, never converted, repeatable
  --number 1=0.5             number input channel, repeatable
  --bool 3=true              on/off input channel, repeatable
  --allow-http               let async.httpGet reach 127.0.0.1
  --no-color-correction      show raw setColor values
  --headless                 no window: run --ticks ticks (default 60), print debug.log + outputs
  --touch-composite          start with the monitor touch composite wired in (GUI)
  --touch 30,16              hold touch input 1 at this pixel (GUI: until you click the monitor)
  --screenshot out.png       (headless) save the last frame, scaled by --scale (default 4)
  --realtime                 (headless) run at 60 ticks per second instead of as fast as possible
  --live                     start the live debugging server (127.0.0.1 only)
  --live-port 52700          port for --live
  --observe                  live server only receives and plots inputs, sends no outputs
```

Headless example:

```sh
cargo run --release -- examples/gauge.lua --headless --ticks 10 --number 1=72 \
  --prop "Gauge Min=0" --prop "Gauge Max=100" --prop "Gauge Label=RPS" --screenshot gauge.png
```

The exit code is 1 if the script hit a Lua error, so this works in CI.

### Examples

| Script | Shows | |
|---|---|---|
| [examples/gauge.lua](examples/gauge.lua) | needle gauge, properties, alarm output | ![](docs/gauge.png) |
| [examples/touch_button.lua](examples/touch_button.lua) | touchscreen toggle button | ![](docs/touch_button.png) |
| [examples/map_waypoint.lua](examples/map_waypoint.lua) | `drawMap`, `screenToMap`/`mapToScreen`, properties, touch | ![](docs/map_waypoint.png) |
| [examples/http_counter.lua](examples/http_counter.lua) | `async.httpGet` + `httpReply` | |

## Live in-game debugging

![Live debugging, with the bridge running in a second simulator standing in for the game](docs/live.png)

Run your script in the simulator while it reads and writes real in-game data:

1. Start the simulator with your script, open the **Live** tab and tick **Run live server** (or start with `--live`). It listens on `127.0.0.1:52700` by default (`--live-port` or the Port box to change it). Only programs on the same computer can connect.
2. Press **Copy bridge script** (or open [examples/live_bridge.lua](examples/live_bridge.lua), about 1.9k characters) and paste it into a Lua block in the game where your script would go.
3. Wire everything your script reads into the bridge block's composite input, and use the bridge block's composite output like your script's output.
4. Spawn the vehicle. The Live tab shows "Connected", samples per second, the round trip in ticks and the last contact time, and the Inputs tab shows the live values.

**How it works.** Each time the bridge's previous request has been answered, it sends all 32 numbers and 32 on/off values to the simulator with `async.httpGet`. Only one request is in flight at a time, so nothing piles up in the game's one-request-per-tick queue. The simulator keeps ticking your script 60 times a second, using the newest inputs it has, and replies with your script's current outputs. The bridge writes them to its composite output and holds them until the next reply. If the simulator is not running, the bridge gets `connect(): Connection refused`, switches its outputs off and retries once a second.

**Things to know:**
- **Latency.** Outputs reach the game a few ticks after the inputs they were computed from. The Live tab shows the round trip as measured by the bridge. I could not test this in the real game. In the simulator-to-simulator test it is 1 tick, and in-game it will be more.
- **Sample rate.** The simulator sees a fresh input sample once per round trip (60 per second in the self test, fewer in-game). Between samples your script sees the previous values, so very fast signals and one-tick pulses can be missed.
- **onDraw** runs in the simulator window. The in-game monitor is not mirrored. For touch, wire the in-game monitor's composite into the bridge's input: touch on the real screen then reaches your script on the documented channels.
- **Observe only** mode (`--observe`): the simulator only receives and plots the inputs and the bridge keeps its outputs off. To watch your real in-game script, wire its outputs into the bridge's input as well.
- Numbers are sent with 9 significant digits, enough for any 32-bit float, so values survive the trip exactly if the game's composite numbers are 32-bit (I believe they are but have not confirmed it). NaN and infinity arrive as 0.
- Requests are at most about 600 characters (32 long numbers) and usually much shorter, since zeros are left out. I found no documented URL length limit for `async.httpGet`.

Wire format: request `/sw?s=<seq>&l=<round trip ticks>&b=<0/1 per channel>&n=<comma separated numbers>`, reply `<seq>;<L or O>;<0/1 per channel>;<numbers>` (trailing zeros dropped on both). See [src/live.rs](src/live.rs).

## Accuracy

Sources used: the game's own Lua help text (as extracted by [gcrtnst/sw-luadocs](https://github.com/gcrtnst/sw-luadocs), v1.15.26), the [Japanese Stormworks wiki](https://wikiwiki.jp/sbarjp/), the [Stormworks fandom wiki](https://stormworks.fandom.com/wiki/Wiki/Guides/Lua/Exploring_the_Stormworks_Lua_API), and two existing simulators, [LifeBoatAPI](https://github.com/nameouschangey/STORMWORKS_VSCodeExtension) and [Pony IDE](https://lua.flaffipony.rocks). Nothing here was tested against the running game.

### Taken from the in-game help (high confidence)

- Function names and argument orders for `input`, `output`, `property`, `screen`, `map` and `async`.
- Composite channels are 1-32.
- Screen functions have no effect in `onTick`; composite input/output has no effect in `onDraw`.
- Touch composite layout: numbers 1-2 = monitor resolution, 3-4 = input 1 X/Y, 5-6 = input 2 X/Y; on/off 1-2 = input 1/2 pressed.
- Globals: `pairs`, `ipairs`, `next`, `tostring`, `tonumber` and the `math`, `table` and `string` libraries. `type` is also available (Japanese wiki, LifeBoatAPI and Pony IDE all agree). `print`, `pcall`, `error`, `select`, `setmetatable`, `require`, `load`, `io`, `os` and so on do **not** exist.
- `drawTextBox` alignment -1..1, defaults to top-left, wraps at spaces, overflows vertically.
- `drawMap` zoom range 0.1-50. HTTP goes to localhost and replies via `httpReply(port, request_body, response_body)`.
- 1000 ms maximum execution time.

### From community wikis (medium confidence)

- `math.atan2` and `table.maxn` do not exist (fandom). The other Lua 5.2 compatibility maths functions (`math.pow`, `math.cosh`, ...) are removed too, to match plain Lua 5.3.
- One HTTP request is sent per tick, extra requests queue (fandom and Japanese wiki).
- The reply when no server is listening is exactly `connect(): Connection refused` (fandom).
- `drawMap` zoom is the width of the screen in km; touch positions stay where the press started (Japanese wiki).
- `onDraw` still runs while the game is paused (fandom).
- Script character limit 4096 (fandom). Only used for a warning; it may have changed.

### Best guesses (please report if wrong)

- **Pixel rules**: coordinates are rounded to the nearest pixel; filled shapes cover pixels whose centre is inside; `drawRect(x, y, w, h)` is one pixel bigger than `drawRectF` (as LifeBoatAPI renders it); lines do not draw their last pixel.
- **Circles** are polygons with 8, 12 or 16 sides depending on radius, following Pony IDE and filp/stormworks-screen-api.
- **Font**: the 4x5 size, 5 px advance, 6 px line height and upper-case-only rendering match the in-game help and other simulators, but the glyph shapes were drawn from scratch for this project, so some letters will look different from the game.
- **Colours**: `setColor` values wrap modulo 256 and the optional colour correction (on by default) uses LifeBoatAPI's approximation `255 * ((c/255)/0.85)^(1/2.4)`. Alpha blends normally; `drawClear` replaces the whole screen.
- **Map transforms**: metres per pixel = `zoom * 1000 / screenWidth`, north is up (screen Y is flipped). This matches Pony IDE; LifeBoatAPI does not flip Y.
- **Out-of-range channels** (0, 33, NaN, ...) are ignored on write and read as 0 / false. Non-integer channels are truncated.
- **Missing property labels** return 0, false or "".
- `input.get*` in `onDraw` still returns the value (with a warning), since the help text is ambiguous for reads.
- The draw colour resets to white at the start of every `onDraw`; map colours persist.
- `screen.getWidth()`/`getHeight()` return 0 outside `onDraw`.

### Not emulated

- The real world map: `drawMap` shows generated islands in the right colour categories, not Sonoran/Arid/Moon terrain.
- Multiple monitors or multiple scripts wired together, video passthrough, and the logic components around the microcontroller.
- Tick slowdowns, multiplayer desync and `onDraw` running at the game's frame rate (the simulator draws once per window frame and ticks at 60 Hz).
- The exact HTTP behaviour on server errors or timeouts (the simulator gives up after 5 s and returns whatever body it received).

## Development

```sh
cargo test
```

Tests cover the live debugging protocol, a simulator-to-simulator run of the bridge against the live server over real HTTP, malformed requests, channel bounds, the stdlib sandbox, draw call recording, offscreen rendering, properties, touch, HTTP, timeouts and the example scripts.

## Planned features
- Addon support
- Component mod support
