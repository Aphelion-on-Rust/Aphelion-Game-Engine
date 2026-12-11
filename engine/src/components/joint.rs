use crate::identity::AssetUuid;
use crate::math::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JointKind {
    /// The two things stay exactly where they are compared to each other, like glued together.
    Fixed,
    /// The two anchor points stay together, but each can turn any way (a ball in a socket, a chain link).
    Ball,
    /// The anchor points stay together and the two can only turn around the axis (a door, a wheel, a pendulum).
    Hinge,
    /// The two can only slide along the axis (a drawer, a piston).
    Slider,
    /// A spring pulls the two anchor points toward `rest_length` apart.
    Spring,
}

named_enum!(JointKind { Fixed, Ball, Hinge, Slider, Spring });

/// Connects this object to another object (or to a fixed point in the world). Both need a Body3D to move,
/// an object without one is treated as fixed in place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint3DData {
    pub kind: JointKind,
    /// The other object. Empty means the joint holds on to a fixed point in the world.
    pub connected: Option<AssetUuid>,
    /// Where the joint is on this object, in the object's own space.
    pub anchor: Vec3,
    /// Where the joint is on the connected object (in its own space), or the point in the world if there is none.
    pub connected_anchor: Vec3,
    /// The axis of a hinge or a slider, in this object's own space.
    pub axis: Vec3,
    /// Stop the hinge or slider at a lowest and highest value.
    pub use_limits: bool,
    /// Lowest value: degrees for a hinge, meters for a slider.
    pub lower_limit: f32,
    /// Highest value: degrees for a hinge, meters for a slider.
    pub upper_limit: f32,
    /// How strongly a spring pulls.
    pub stiffness: f32,
    /// How much a spring slows its own movement.
    pub damping: f32,
    /// How far apart a spring wants the anchors.
    pub rest_length: f32,
    /// Let the two objects collide with each other (by default they don't).
    pub collide_connected: bool,
}

impl Default for Joint3DData {
    fn default() -> Self {
        Self {
            kind: JointKind::Hinge,
            connected: None,
            anchor: Vec3::ZERO,
            connected_anchor: Vec3::ZERO,
            axis: Vec3::new(0.0, 0.0, 1.0),
            use_limits: false,
            lower_limit: -45.0,
            upper_limit: 45.0,
            stiffness: 100.0,
            damping: 5.0,
            rest_length: 1.0,
            collide_connected: false,
        }
    }
}
