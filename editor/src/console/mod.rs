//! The Console: what scripts (and the engine) write to the log while the game runs.
//!
//! - interface.rs   the lines
//! - model.rs       `ConsoleModel`
//! - controller.rs  adding lines (the oldest are dropped when there are too many) and clearing
//! - query.rs       counts for the panel

pub mod controller;
pub mod interface;
pub mod model;
pub mod query;

pub use controller::ConsoleController;
pub use interface::{ConsoleData, ConsoleLine};
pub use model::ConsoleModel;
