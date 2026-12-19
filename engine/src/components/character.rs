use crate::math::Vec3;
use serde::{Deserialize, Serialize};

/// A character that walks: an upright capsule that slides along walls, steps up low ledges, follows slopes and
/// jumps. Game code (or the arrow keys / WASD in Play mode) tells it how fast to walk, the physics does the rest.
/// An object with this component is moved by it, so it does not use a Body3D.
/// (It does the work of a character controller.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CharacterBodyData {
    /// The whole height of the capsule, round ends included.
    pub height: f32,
    pub radius: f32,
    /// Where the middle of the capsule is, in the object's own space.
    pub center: Vec3,
    /// The highest ledge it walks up without jumping.
    pub step_height: f32,
    /// The steepest slope it can stand on and walk up. On steeper ground it slides.
    pub max_slope_degrees: f32,
}

impl Default for CharacterBodyData {
    fn default() -> Self {
        Self { height: 2.0, radius: 0.5, center: Vec3::ZERO, step_height: 0.3, max_slope_degrees: 45.0 }
    }
}
