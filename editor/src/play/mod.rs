//! Play mode: press Play and the scene comes alive with physics, press Stop and everything is put back.
//!
//! - interface.rs   the state (stopped, playing, paused), the saved copy of the scene, the clock
//! - model.rs       `PlayModel`
//! - query.rs       questions the views ask ("are we playing?", the text for the toolbar)
//! - runtime.rs     the physics world, the scripts and the log while playing
//! - controller.rs  start, pause, stop, and moving time forward
//!
//! The physics world and the scripts (`PlayRuntime`) are not saved data, so the app holds them while playing.

pub mod controller;
pub mod interface;
pub mod model;
pub mod query;
pub mod runtime;

pub use controller::PlayController;
pub use interface::{PlayData, PlayInput, PlayRequest, PlayState};
pub use model::PlayModel;
pub use runtime::PlayRuntime;
