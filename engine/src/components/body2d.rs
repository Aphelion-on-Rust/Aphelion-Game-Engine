use super::body::BodyKind;
use serde::{Deserialize, Serialize};

/// Makes an object move like a physical thing in 2D: it falls, bumps into other 2D things and spins around Z.
/// Its Collider2D components give it its shape. (It does the work of a 2D rigidbody.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body2DData {
    pub kind: BodyKind,
    pub mass: f32,
    pub gravity_scale: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    /// Never turns (a platformer character that must stay upright).
    pub freeze_rotation: bool,
}

impl Default for Body2DData {
    fn default() -> Self {
        Self { kind: BodyKind::Dynamic, mass: 1.0, gravity_scale: 1.0, linear_damping: 0.0, angular_damping: 0.05, freeze_rotation: false }
    }
}
