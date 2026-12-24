use crate::math::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Collider2DShape {
    /// A rectangle with sides `size`.
    Box,
    /// A circle with `radius`.
    Circle,
    /// A stadium: a rectangle with round ends. `radius` and `height` (the round ends count in the height), standing along Y.
    Capsule,
}

named_enum!(Collider2DShape { Box, Circle, Capsule });

/// Something solid in 2D. 2D things live in the XY plane: the Z position of an object does not matter for what it
/// hits, and it only turns around Z. (It does the work of the 2D colliders.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collider2DData {
    pub shape: Collider2DShape,
    /// Where the shape is, in the object's own space.
    pub offset: Vec2,
    /// The sides of a box.
    pub size: Vec2,
    pub radius: f32,
    /// The height of a capsule.
    pub height: f32,
    /// A trigger is not solid: things pass through it and it sends events.
    pub trigger: bool,
    pub friction: f32,
    pub bounciness: f32,
}

impl Default for Collider2DData {
    fn default() -> Self {
        Self {
            shape: Collider2DShape::Box,
            offset: Vec2::ZERO,
            size: Vec2::new(1.0, 1.0),
            radius: 0.5,
            height: 2.0,
            trigger: false,
            friction: 0.5,
            bounciness: 0.0,
        }
    }
}
