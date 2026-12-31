//! What scripts can do, and how they are run.
//!
//! - interface.rs   `ScriptApi`: the list of things a script can ask the engine for (the same list the C# host
//!                  hands to C#: log, find objects, move them, read keys and time, physics, script fields)
//! - game_world.rs  `GameWorld`: the real `ScriptApi`, working on the scene, the physics world and the input
//! - session.rs     `ScriptSession`: runs the lifecycle (Awake, Start, Update ...) and the physics events for a host
//! - native.rs      `NativeHost`: a host for scripts written in Rust (used by tests and by games without C#)
//!
//! A host (`ScriptHost`) is what actually calls a script. The C# host (step 9b) calls the methods of the C# class;
//! the native host calls a Rust function. Both get the same `ScriptApi`, so a script does the same either way.

pub mod game_world;
pub mod interface;
pub mod native;
pub mod session;

pub use game_world::GameWorld;
pub use interface::{LogLevel, LogLine, ScriptApi, ScriptRayHit, ScriptTime};
pub use native::NativeHost;
pub use session::ScriptSession;
