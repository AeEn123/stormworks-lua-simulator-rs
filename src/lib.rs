//! Stormworks Lua microcontroller simulator.
//!
//! - [`sim`]: the Lua sandbox and Stormworks API (input/output/property/screen/map/async/debug)
//! - [`screen`]: draw call recording, software rasteriser, font and stand-in map
//! - [`headless`]: run scripts without a window (CLI, tests)
//! - [`gui`]: the egui front end

pub mod gui;
pub mod headless;
pub mod live;
pub mod locale;
pub mod screen;
pub mod sim;
