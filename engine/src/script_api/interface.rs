use crate::identity::{AssetUuid, ComponentId};
use crate::input::{KeyCode, MouseButton};
use crate::inspect::FieldValue;
use crate::math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogLevel {
    Info,
    Warning,
    Error,
}

/// One line a script (or the engine) wrote to the log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    pub level: LogLevel,
    /// The object whose script wrote it, if there is one.
    pub object: Option<AssetUuid>,
    pub message: String,
}

/// The clock, as scripts see it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScriptTime {
    /// How long the last frame took.
    pub delta: f32,
    /// How long one physics step is.
    pub fixed_delta: f32,
    /// Seconds since the game started.
    pub elapsed: f32,
    pub frame: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptRayHit {
    pub object: AssetUuid,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
}

/// Everything a script can do. Every method that changes something returns whether it worked
/// (false: the object does not exist, or does not have what is needed). Positions are in the object's parent
/// space ("local") unless it says "world"; rotations are Euler angles in degrees.
pub trait ScriptApi {
    // ----- log -----
    fn log(&mut self, level: LogLevel, object: Option<AssetUuid>, message: &str);

    // ----- the scene -----
    fn find_object(&self, name: &str) -> Option<AssetUuid>;
    fn object_name(&self, object: &AssetUuid) -> Option<String>;
    fn parent(&self, object: &AssetUuid) -> Option<AssetUuid>;
    fn children(&self, object: &AssetUuid) -> Vec<AssetUuid>;
    /// Switched on, and so are all its parents.
    fn is_active(&self, object: &AssetUuid) -> bool;
    fn set_active(&mut self, object: &AssetUuid, active: bool) -> bool;
    /// Removes the object and everything under it.
    fn destroy(&mut self, object: &AssetUuid) -> bool;

    // ----- the transform -----
    fn position(&self, object: &AssetUuid) -> Option<Vec3>;
    fn set_position(&mut self, object: &AssetUuid, position: Vec3) -> bool;
    fn world_position(&self, object: &AssetUuid) -> Option<Vec3>;
    fn rotation(&self, object: &AssetUuid) -> Option<Vec3>;
    fn set_rotation(&mut self, object: &AssetUuid, rotation: Vec3) -> bool;
    fn scale(&self, object: &AssetUuid) -> Option<Vec3>;
    fn set_scale(&mut self, object: &AssetUuid, scale: Vec3) -> bool;

    // ----- time and input -----
    fn time(&self) -> ScriptTime;
    fn key_down(&self, key: KeyCode) -> bool;
    /// True for one frame, the frame the key went down.
    fn key_pressed(&self, key: KeyCode) -> bool;
    fn key_released(&self, key: KeyCode) -> bool;
    fn mouse_down(&self, button: MouseButton) -> bool;
    fn mouse_pressed(&self, button: MouseButton) -> bool;
    fn mouse_position(&self) -> Vec2;
    fn mouse_delta(&self) -> Vec2;
    fn scroll_delta(&self) -> f32;

    // ----- physics (all of these are false / None when the game has no physics) -----
    fn velocity(&self, object: &AssetUuid) -> Option<Vec3>;
    fn set_velocity(&mut self, object: &AssetUuid, velocity: Vec3) -> bool;
    fn add_impulse(&mut self, object: &AssetUuid, impulse: Vec3) -> bool;
    fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<ScriptRayHit>;
    /// Tells a character (an object with a CharacterBody) how fast to walk, and to jump if `jump_speed` is given.
    fn set_character_input(&mut self, object: &AssetUuid, wish_velocity: Vec3, jump_speed: Option<f32>) -> bool;
    fn is_grounded(&self, object: &AssetUuid) -> bool;

    // ----- the fields of a script (what the Inspector shows) -----
    fn script_field(&self, object: &AssetUuid, component: ComponentId, name: &str) -> Option<FieldValue>;
    fn set_script_field(&mut self, object: &AssetUuid, component: ComponentId, name: &str, value: FieldValue) -> bool;
}
