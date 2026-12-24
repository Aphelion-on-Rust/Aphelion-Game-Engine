use crate::identity::AssetUuid;
use crate::math::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Joint2DKind {
    /// The two stay as they were compared to each other.
    Fixed,
    /// The anchor points stay together and the two can only turn (around Z, the only way things turn in 2D).
    Hinge,
    /// The two can only slide along the axis.
    Slider,
    /// A spring pulls the anchors toward `rest_length` apart.
    Spring,
}

named_enum!(Joint2DKind { Fixed, Hinge, Slider, Spring });

/// A joint between two 2D objects (or an object and a point in the world). Works like `Joint3D`, in the XY plane.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint2DData {
    pub kind: Joint2DKind,
    /// The other object. Empty holds on to a fixed point in the world.
    pub connected: Option<AssetUuid>,
    /// Where the joint is on this object, in the object's own space.
    pub anchor: Vec2,
    /// Where it is on the connected object (in its own space), or the point in the world if there is none.
    pub connected_anchor: Vec2,
    /// The direction a slider moves in, in this object's own space.
    pub axis: Vec2,
    pub use_limits: bool,
    /// Lowest value: degrees for a hinge, meters for a slider.
    pub lower_limit: f32,
    /// Highest value: degrees for a hinge, meters for a slider.
    pub upper_limit: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub rest_length: f32,
    pub collide_connected: bool,
}

impl Default for Joint2DData {
    fn default() -> Self {
        Self {
            kind: Joint2DKind::Hinge,
            connected: None,
            anchor: Vec2::ZERO,
            connected_anchor: Vec2::ZERO,
            axis: Vec2::new(1.0, 0.0),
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
