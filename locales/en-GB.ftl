# Language info
language-name = English

app-title = Stormworks Lua Simulator

# Toolbar
toolbar-script = Script:
toolbar-script-hint = path/to/script.lua (or drop a file on the window)
toolbar-load = Load
toolbar-reload = Reload
toolbar-reload-tip = Restart the script from scratch, like respawning the vehicle
toolbar-auto-reload = Auto-reload on save
toolbar-auto-reload-tip = Watch the script file and reload it whenever it changes on disk
toolbar-pause = Pause
toolbar-resume = Resume
toolbar-step = Step
toolbar-step-tip = Run a single tick while paused
toolbar-allow-http = Allow HTTP to localhost
toolbar-allow-http-tip = Off: async.httpGet gets "connect(): Connection refused", as if no server was running. On: real GET requests are sent to http://127.0.0.1:<port>, like the game does.

# Status bar
status-tick = Tick { $tick }
status-chars = { $count } / { $limit } characters
status-chars-tip = The character limit is taken from the Stormworks wiki and may be out of date
status-no-script = No script loaded
status-running = Running
status-paused = Paused (onDraw still runs, like the game when paused)
status-error = Stopped: Lua error
error-banner = The script stopped with an error. Fix it and save (auto-reload) or press Reload.
error-reading-script = Could not read { $file }: { $error }

# Tabs
tab-screen = Monitor
tab-inputs = Inputs
tab-outputs = Outputs
tab-properties = Properties
tab-console = Console

# Monitor tab
screen-monitor = Monitor size:
screen-touch = Touch
screen-touch-tip = Wire the monitor's touchscreen composite into the script's input: numbers 1-2 = resolution, 3-4 = input 1 X/Y, 5-6 = input 2 X/Y; on/off 1-2 = input 1/2 pressed
screen-color-correction = Colour correction
screen-color-correction-tip = Approximate how in-game monitors brighten colours (formula from LifeBoatAPI, not taken from the game)
screen-pixel = Pixel { $x }, { $y }
screen-pixel-none = Pixel -, -
screen-scale = Zoom { $scale }x
screen-touch-help = Left click / E = touch 1, right click / Q = touch 2
screen-touch-off = Touch is off: tick Touch to wire the monitor's touch composite into the inputs

# Inputs tab
inputs-slider-range = Slider range
inputs-reset = Reset all
inputs-touch-note = Channels written by the monitor's touch composite are locked while Touch is on.
inputs-from-monitor = monitor
col-channel = Ch
col-number = Number
col-bool = On/off
col-history = Last 4 s

# Outputs tab
outputs-range = min { $min }, max { $max }

# Properties tab
props-note = Read by property.getNumber / getBool / getText. Labels are case-sensitive. Changes apply on the next tick.
props-label = Label
props-type = Type
props-value = Value
props-type-number = Number
props-type-bool = On/off
props-type-text = Text
props-add = Add property
props-remove = Remove
props-default-name = Property { $n }

# Console tab
console-clear = Clear
console-autoscroll = Auto-scroll
console-lines = { $count } lines
level-script = log
level-info = info
level-warning = warning
level-error = error
log-welcome = Load a script with the box above, by dropping a .lua file on the window, or from the command line.
log-reloaded = Loaded { $file }

# Simulator warnings
warn-screen-outside-draw = screen.{ $func } called outside onDraw: it has no effect (in-game help: screen functions have no effect in onTick)
warn-io-read-in-draw = { $func } called in onDraw: the in-game help says composite input/output has no effect in onDraw. The simulator still returns the value; the game may not.
warn-io-write-in-draw = { $func } called in onDraw: ignored (in-game help: composite input/output functions have no effect in onDraw)
warn-bad-channel = { $func }({ $index }, ...): channel must be 1-32, call ignored
warn-missing-property = property.{ $func }("{ $label }"): no property with that label (labels are case-sensitive), returning a default
warn-http-slash = async.httpGet path "{ $path }" does not start with "/" (the in-game help says it must)
warn-http-disabled = async.httpGet(port { $port }, "{ $path }") was not sent: HTTP is disabled, so the script gets "connect(): Connection refused"
warn-char-limit = Script is { $count } characters; the in-game editor limit is believed to be { $limit }
error-timeout = script exceeded the maximum execution time ({ $ms } ms)

# Headless mode
headless-outputs = Outputs (non-zero channels: number, on/off):
headless-outputs-none = (all zero / off)
headless-screenshot-saved = Saved monitor screenshot to { $file }
headless-screenshot-failed = Could not save screenshot: { $error }
headless-no-frame = No frame to save: the script has no onDraw
