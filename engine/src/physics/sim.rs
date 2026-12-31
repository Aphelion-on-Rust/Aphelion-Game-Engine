//! Moving bodies: gravity, damping, collisions with friction and bounce, turning, and events.
//!
//! How it works, in short:
//! - Time is cut into small steps (`substeps`). In each: bodies move and turn with their velocities, then
//!   touching shapes are pushed apart and their velocities are fixed (`iterations` times, so stacks settle).
//! - Every touching pair has several contact points (`manifold.rs`). A push at a point away from the middle of
//!   a body also makes it spin, so boxes tip over, settle flat, and balls roll.
//! - Dynamic bodies are moved by physics. Kinematic bodies move only with the velocity you give them,
//!   but dynamic bodies can't push through them. Static bodies (objects with a collider but no Body3D, or
//!   a Static body) never move.
//! - Triggers are not solid. They only report when something enters or leaves them.
//! - Characters (`add_character`) walk by game code's wish: they slide along walls, climb steps, follow slopes and jump.
//!   To everything else they are a kinematic capsule: dynamic bodies can't go through them.
//! - 2D bodies are the same thing kept in the XY plane (`BodyParams::plane`): they only turn around Z, the Z of the
//!   object is ignored for what they hit and given back when positions are read.
//! - Joints (`add_joint`) hold two bodies together in different ways: fixed, ball, hinge, slider and spring.
//!
//! Limits: the origin of an object is treated as its center of mass, there is no sleeping or fast-body
//! protection, and every pair of bodies is tested (a faster broad phase comes later).

use super::character::{CharacterController, CharacterSettings};
use super::convex::Convex;
use super::gjk::{overlaps, penetration};
use super::manifold::contacts;
use super::raycast::{raycast, RayHit};
use super::world::{extract_colliders, extract_colliders_2d, WorldCollider};
use crate::components::{BodyKind, ColliderShape, Joint2DKind, JointKind};
use crate::identity::AssetUuid;
use crate::scene::transform::world_matrix;
use crate::scene::interface::GameObjectData;
use crate::scene::{query, ComponentData, SceneData};
use glam::{EulerRot, Mat3, Quat, Vec3};
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicsSettings {
    pub gravity: Vec3,
    /// How many small steps one `step` is cut into.
    pub substeps: u32,
    /// How many times per small step the contacts are fixed.
    pub iterations: u32,
}

impl Default for PhysicsSettings {
    fn default() -> Self {
        Self { gravity: Vec3::new(0.0, -9.81, 0.0), substeps: 4, iterations: 4 }
    }
}

/// How a body behaves. (Shapes come from its colliders.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyParams {
    pub kind: BodyKind,
    pub mass: f32,
    pub gravity_scale: f32,
    pub linear_damping: f32,
    /// Slows the spinning (0 = never, bigger = faster).
    pub angular_damping: f32,
    /// A body that can't turn.
    pub lock_rotation: bool,
    /// Some(z) makes a 2D body: it stays in the XY plane, only turns around Z, and its Z (given here) is not used for
    /// collisions and is what `body_position` and `poses` report.
    pub plane: Option<f32>,
}

impl Default for BodyParams {
    fn default() -> Self {
        Self {
            kind: BodyKind::Dynamic,
            mass: 1.0,
            gravity_scale: 1.0,
            linear_damping: 0.0,
            angular_damping: 0.05,
            lock_rotation: false,
            plane: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicsEventKind {
    /// Two solid bodies started touching.
    CollisionEnter,
    CollisionExit,
    /// A body went into a trigger.
    TriggerEnter,
    TriggerExit,
}

/// Something that happened between two objects during a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicsEvent {
    pub kind: PhysicsEventKind,
    pub a: AssetUuid,
    pub b: AssetUuid,
}

struct SimCollider {
    /// The shape. Its position and rotation are only the starting ones, the real ones come from the body.
    shape: WorldCollider,
    /// Where the collider is inside the body (in the body's own space).
    offset: Vec3,
    /// How the collider is turned inside the body.
    rotation: Quat,
}

struct SimBody {
    object: AssetUuid,
    kind: BodyKind,
    /// The origin of the object in the world (also its center of mass).
    position: Vec3,
    rotation: Quat,
    velocity: Vec3,
    /// Radians per second around each axis of the world.
    angular_velocity: Vec3,
    /// 1 / mass for dynamic bodies, 0 for everything that can't be pushed.
    inverse_mass: f32,
    /// How hard it is to turn the body, inverted, in the body's own space. Zero for bodies that can't turn.
    inverse_inertia: Mat3,
    gravity_scale: f32,
    linear_damping: f32,
    angular_damping: f32,
    /// For a 2D body: the Z it is reported at (its real Z is always 0 inside the world).
    plane: Option<f32>,
    colliders: Vec<SimCollider>,
}

impl SimBody {
    /// The inverse inertia in world axes.
    fn world_inverse_inertia(&self) -> Mat3 {
        let turn = Mat3::from_quat(self.rotation);

        turn * self.inverse_inertia * turn.transpose()
    }

    /// Where a collider is now: its middle and its turn, in the world.
    fn collider_pose(&self, collider: &SimCollider) -> (Vec3, Quat) {
        (self.position + self.rotation * collider.offset, self.rotation * collider.rotation)
    }

    fn convex(&self, collider: &SimCollider) -> Convex {
        let (position, rotation) = self.collider_pose(collider);

        Convex::new(&collider.shape, position).with_rotation(rotation)
    }
}

/// The volume of a shape, used to share the mass of a body between its colliders.
fn volume(collider: &WorldCollider) -> f32 {
    match collider.shape {
        ColliderShape::Box => collider.size.x * collider.size.y * collider.size.z,
        ColliderShape::Sphere => 4.0 / 3.0 * PI * collider.radius.powi(3),
        ColliderShape::Cylinder => PI * collider.radius * collider.radius * collider.height,
        ColliderShape::Capsule => {
            PI * collider.radius * collider.radius * collider.half_straight() * 2.0 + 4.0 / 3.0 * PI * collider.radius.powi(3)
        }
        ColliderShape::Prism => {
            let sides = collider.sides as f32;

            0.5 * sides * collider.radius * collider.radius * (2.0 * PI / sides).sin() * collider.height
        }
    }
    .max(1e-6)
}

/// How hard a shape is to turn around each of its own axes, for a mass of 1. A capsule and a prism are treated
/// as a cylinder (close enough for a game).
fn unit_inertia(collider: &WorldCollider) -> Vec3 {
    match collider.shape {
        ColliderShape::Box => {
            let size = collider.size;

            Vec3::new(size.y * size.y + size.z * size.z, size.x * size.x + size.z * size.z, size.x * size.x + size.y * size.y) / 12.0
        }
        ColliderShape::Sphere => Vec3::splat(0.4 * collider.radius * collider.radius),
        ColliderShape::Cylinder | ColliderShape::Capsule | ColliderShape::Prism => {
            let radius = if collider.shape == ColliderShape::Prism { collider.radius * 0.95 } else { collider.radius };
            let side = (3.0 * radius * radius + collider.height * collider.height) / 12.0;

            Vec3::new(side, 0.5 * radius * radius, side)
        }
    }
}

/// The inverse inertia of a whole body from its solid colliders: each takes a share of the mass by its volume.
fn inverse_inertia(colliders: &[SimCollider], mass: f32) -> Mat3 {
    let solid: Vec<&SimCollider> = colliders.iter().filter(|collider| !collider.shape.trigger).collect();
    let mut tensor = Mat3::ZERO;

    if solid.is_empty() {
        // Nothing solid to measure: act like a small ball.
        tensor = Mat3::from_diagonal(Vec3::splat(0.4 * mass * 0.25));
    } else {
        let total: f32 = solid.iter().map(|collider| volume(&collider.shape)).sum();

        for collider in solid {
            let share = mass * volume(&collider.shape) / total;
            let turn = Mat3::from_quat(collider.rotation);
            let own = Mat3::from_diagonal(unit_inertia(&collider.shape) * share);
            let offset = collider.offset;
            // The parallel axis rule: a shape away from the center is harder to turn.
            let outer = Mat3::from_cols(offset * offset.x, offset * offset.y, offset * offset.z);

            tensor += turn * own * turn.transpose();
            tensor += (Mat3::from_diagonal(Vec3::splat(offset.length_squared())) - outer) * share;
        }
    }

    if tensor.determinant().abs() > 1e-12 {
        tensor.inverse()
    } else {
        Mat3::ZERO
    }
}

/// How strongly joints pull their anchors together: the share of the error fixed per small step.
const JOINT_BETA: f32 = 0.2;

/// A joint between two bodies. Give it to `add_joint`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointParams {
    pub a: AssetUuid,
    /// The other object. None holds on to a fixed point in the world.
    pub b: Option<AssetUuid>,
    pub kind: JointKind,
    /// The joint's place on `a`, in a's own space.
    pub anchor_a: Vec3,
    /// The joint's place on `b` in b's own space, or the point in the world if there is no `b`.
    pub anchor_b: Vec3,
    /// The axis of a hinge or slider, in a's own space.
    pub axis: Vec3,
    pub use_limits: bool,
    /// Lowest value: radians for a hinge, meters for a slider.
    pub lower: f32,
    /// Highest value: radians for a hinge, meters for a slider.
    pub upper: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub rest_length: f32,
    /// Let the two bodies collide with each other.
    pub collide_connected: bool,
}

impl JointParams {
    /// A joint of `kind` with everything else at its default (anchors in the middle, axis Z, no limits).
    pub fn new(a: AssetUuid, b: Option<AssetUuid>, kind: JointKind) -> Self {
        Self {
            a,
            b,
            kind,
            anchor_a: Vec3::ZERO,
            anchor_b: Vec3::ZERO,
            axis: Vec3::Z,
            use_limits: false,
            lower: 0.0,
            upper: 0.0,
            stiffness: 0.0,
            damping: 0.0,
            rest_length: 1.0,
            collide_connected: false,
        }
    }
}

/// A joint as the world keeps it. A joint to the world is a joint to a hidden static body at the origin,
/// so there is always a body on both sides.
#[derive(Clone, Copy)]
struct SimJoint {
    a: usize,
    b: usize,
    kind: JointKind,
    anchor_a: Vec3,
    anchor_b: Vec3,
    axis_a: Vec3,
    axis_b: Vec3,
    /// How b was turned compared to a when the joint was made. A fixed joint keeps it, a hinge measures its angle from it.
    relative: Quat,
    /// How far b was along the axis when the joint was made. A slider measures from it.
    slide_start: f32,
    use_limits: bool,
    lower: f32,
    upper: f32,
    stiffness: f32,
    damping: f32,
    rest_length: f32,
}

/// What happened in one `step_report`: the changes, and what is touching right now (for the "stay" events of scripts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepReport {
    pub events: Vec<PhysicsEvent>,
    /// Pairs of solid bodies that touch now.
    pub touching: Vec<(AssetUuid, AssetUuid)>,
    /// Pairs where something is inside a trigger now.
    pub in_triggers: Vec<(AssetUuid, AssetUuid)>,
}

/// A walking character. Its body is a kinematic capsule that the controller moves.
struct SimCharacter {
    body: usize,
    controller: CharacterController,
    /// The wanted walking velocity (x and z).
    wish: Vec3,
    jump: Option<f32>,
}

/// Pairs are remembered as the indexes of the two bodies, smaller first.
type Pair = (usize, usize);

/// What one contact point remembers during one small step.
struct ContactState {
    /// How hard the two are pressed together so far (the normal impulse added up).
    pressed: f32,
    /// The friction impulse so far.
    slid: Vec3,
    /// The speed the shapes should leave each other with (bounce).
    bounce: f32,
}

pub struct PhysicsWorld {
    settings: PhysicsSettings,
    bodies: Vec<SimBody>,
    touching: HashSet<Pair>,
    inside_triggers: HashSet<Pair>,
    joints: Vec<SimJoint>,
    characters: Vec<SimCharacter>,
    /// Pairs of bodies joined by a joint that does not let them collide.
    no_collide: HashSet<Pair>,
}

/// Where a body is for the outside: a 2D body at its own Z, everything else where it really is.
fn reported(body: &SimBody) -> Vec3 {
    match body.plane {
        Some(z) => Vec3::new(body.position.x, body.position.y, z),
        None => body.position,
    }
}

/// A push of `impulse` at `point`: it moves the bodies and turns them. `a` gets it backwards, `b` forwards.
fn push(a: &mut SimBody, b: &mut SimBody, point: Vec3, impulse: Vec3, inverse_a: Mat3, inverse_b: Mat3) {
    let (arm_a, arm_b) = (point - a.position, point - b.position);

    a.velocity -= impulse * a.inverse_mass;
    a.angular_velocity -= inverse_a * arm_a.cross(impulse);
    b.velocity += impulse * b.inverse_mass;
    b.angular_velocity += inverse_b * arm_b.cross(impulse);
}

impl PhysicsWorld {
    pub fn new(settings: PhysicsSettings) -> Self {
        Self {
            settings,
            bodies: Vec::new(),
            touching: HashSet::new(),
            inside_triggers: HashSet::new(),
            joints: Vec::new(),
            characters: Vec::new(),
            no_collide: HashSet::new(),
        }
    }

    /// Builds the world from a scene: every active object with a Body3D or a collider. Objects with a collider
    /// but no body are static. The body's origin and turn are the object's position and turn in the world.
    pub fn from_scene(scene: &SceneData, settings: PhysicsSettings) -> Self {
        let mut world = Self::new(settings);
        let colliders = extract_colliders(scene);
        let colliders_2d = extract_colliders_2d(scene);

        for object in &scene.objects {
            if !query::is_active_in_hierarchy(&scene.objects, &object.uuid) {
                continue;
            }

            // An object with a 2D collider, body or joint is a 2D object: it keeps to the XY plane.
            if object.components.iter().any(|entry| matches!(entry.data, ComponentData::Collider2D(_) | ComponentData::Body2D(_) | ComponentData::Joint2D(_))) {
                world.add_planar_object(scene, object, &colliders_2d);
                continue;
            }

            let body = object.components.iter().find_map(|entry| match &entry.data {
                ComponentData::Body3D(body) => Some(body.clone()),
                _ => None,
            });
            let own: Vec<WorldCollider> = colliders.iter().filter(|collider| collider.object == object.uuid).cloned().collect();

            let has_joint = object.components.iter().any(|entry| matches!(entry.data, ComponentData::Joint3D(_)));
            let character = object.components.iter().find_map(|entry| match &entry.data {
                ComponentData::CharacterBody(character) => Some(character.clone()),
                _ => None,
            });

            if body.is_none() && own.is_empty() && !has_joint && character.is_none() {
                continue;
            }

            let matrix = world_matrix(&scene.objects, &object.uuid);
            let origin = matrix.map_or(Vec3::ZERO, |matrix| matrix.w_axis.truncate());
            let rotation = match matrix {
                Some(matrix) if matrix.to_scale_rotation_translation().0.min_element().abs() > 1e-6 => matrix.to_scale_rotation_translation().1,
                _ => Quat::IDENTITY,
            };
            // An object with a CharacterBody is moved by the character controller, whatever else it has.
            if let Some(character) = character {
                let settings = CharacterSettings {
                    height: character.height,
                    radius: character.radius,
                    center: Vec3::new(character.center.x, character.center.y, character.center.z),
                    step_height: character.step_height,
                    max_slope: character.max_slope_degrees.to_radians(),
                };

                world.add_character(object.uuid, settings, origin, rotation);
                continue;
            }

            let params = match body {
                Some(body) => BodyParams {
                    kind: body.kind,
                    mass: body.mass,
                    gravity_scale: body.gravity_scale,
                    linear_damping: body.linear_damping,
                    angular_damping: body.angular_damping,
                    lock_rotation: body.lock_rotation,
                    plane: None,
                },
                None => BodyParams { kind: BodyKind::Static, ..Default::default() },
            };

            world.add_body(object.uuid, params, origin, rotation, own);
        }

        // Joints go in last, when every body exists. A joint to something that is not in the world is left out.
        for object in &scene.objects {
            for entry in &object.components {
                // A 2D joint: the same joints, in the XY plane (a hinge turns around Z, a slider moves along `axis`).
                if let ComponentData::Joint2D(joint) = &entry.data {
                    let kind = match joint.kind {
                        Joint2DKind::Fixed => JointKind::Fixed,
                        Joint2DKind::Hinge => JointKind::Hinge,
                        Joint2DKind::Slider => JointKind::Slider,
                        Joint2DKind::Spring => JointKind::Spring,
                    };
                    let mut params = JointParams::new(object.uuid, joint.connected, kind);
                    let unit = if kind == JointKind::Hinge { PI / 180.0 } else { 1.0 };

                    params.anchor_a = Vec3::new(joint.anchor.x, joint.anchor.y, 0.0);
                    params.anchor_b = Vec3::new(joint.connected_anchor.x, joint.connected_anchor.y, 0.0);
                    params.axis = if kind == JointKind::Slider { Vec3::new(joint.axis.x, joint.axis.y, 0.0) } else { Vec3::Z };
                    params.use_limits = joint.use_limits;
                    params.lower = joint.lower_limit * unit;
                    params.upper = joint.upper_limit * unit;
                    params.stiffness = joint.stiffness;
                    params.damping = joint.damping;
                    params.rest_length = joint.rest_length;
                    params.collide_connected = joint.collide_connected;
                    world.add_joint(params);
                    continue;
                }

                let ComponentData::Joint3D(joint) = &entry.data else {
                    continue;
                };
                let vector = |v: &crate::math::Vec3| Vec3::new(v.x, v.y, v.z);
                let mut params = JointParams::new(object.uuid, joint.connected, joint.kind);

                params.anchor_a = vector(&joint.anchor);
                params.anchor_b = vector(&joint.connected_anchor);
                params.axis = vector(&joint.axis);
                params.use_limits = joint.use_limits;
                // The component says degrees for a hinge, the world works in radians.
                let unit = if joint.kind == JointKind::Hinge { PI / 180.0 } else { 1.0 };

                params.lower = joint.lower_limit * unit;
                params.upper = joint.upper_limit * unit;
                params.stiffness = joint.stiffness;
                params.damping = joint.damping;
                params.rest_length = joint.rest_length;
                params.collide_connected = joint.collide_connected;
                world.add_joint(params);
            }
        }

        world
    }

    /// A 2D object: a body that keeps to the XY plane. Its Z is remembered and given back, and it only turns around Z.
    fn add_planar_object(&mut self, scene: &SceneData, object: &GameObjectData, colliders: &[WorldCollider]) {
        let Some(matrix) = world_matrix(&scene.objects, &object.uuid) else {
            return;
        };
        let (scale, rotation, _) = matrix.to_scale_rotation_translation();
        let angle = if scale.min_element().abs() > 1e-6 { rotation.to_euler(EulerRot::YXZ).2 } else { 0.0 };
        let origin = matrix.w_axis.truncate();
        let body = object.components.iter().find_map(|entry| match &entry.data {
            ComponentData::Body2D(body) => Some(body.clone()),
            _ => None,
        });
        let params = match body {
            Some(body) => BodyParams {
                kind: body.kind,
                mass: body.mass,
                gravity_scale: body.gravity_scale,
                linear_damping: body.linear_damping,
                angular_damping: body.angular_damping,
                lock_rotation: body.freeze_rotation,
                plane: Some(origin.z),
            },
            // A 2D collider without a body never moves.
            None => BodyParams { kind: BodyKind::Static, plane: Some(origin.z), ..Default::default() },
        };
        let own: Vec<WorldCollider> = colliders.iter().filter(|collider| collider.object == object.uuid).cloned().collect();

        self.add_body(object.uuid, params, Vec3::new(origin.x, origin.y, 0.0), Quat::from_rotation_z(angle), own);
    }

    /// Adds a body. The colliders are given where they are in the world right now, `position` and `rotation`
    /// are the body's own.
    pub fn add_body(&mut self, object: AssetUuid, params: BodyParams, position: Vec3, rotation: Quat, colliders: Vec<WorldCollider>) {
        // A 2D body lives in the plane Z = 0 and only turns around Z.
        let (position, rotation) = match params.plane {
            Some(_) => (Vec3::new(position.x, position.y, 0.0), Quat::from_rotation_z(rotation.to_euler(EulerRot::YXZ).2)),
            None => (position, rotation),
        };
        let dynamic = params.kind == BodyKind::Dynamic;
        let inverse_mass = if dynamic { 1.0 / params.mass.max(0.001) } else { 0.0 };
        let turn_back = rotation.inverse();
        let colliders: Vec<SimCollider> = colliders
            .into_iter()
            .map(|shape| SimCollider { offset: turn_back * (shape.position - position), rotation: turn_back * shape.rotation, shape })
            .collect();
        let mut inertia = if dynamic && !params.lock_rotation { inverse_inertia(&colliders, params.mass.max(0.001)) } else { Mat3::ZERO };

        // Turning around X or Y is impossible in 2D, so only the Z part is kept.
        if params.plane.is_some() {
            inertia = Mat3::from_diagonal(Vec3::new(0.0, 0.0, inertia.col(2)[2]));
        }

        self.bodies.push(SimBody {
            object,
            kind: params.kind,
            position,
            rotation,
            velocity: Vec3::ZERO,
            angular_velocity: Vec3::ZERO,
            inverse_mass,
            inverse_inertia: inertia,
            gravity_scale: params.gravity_scale,
            linear_damping: params.linear_damping.max(0.0),
            angular_damping: params.angular_damping.max(0.0),
            plane: params.plane,
            colliders,
        });
    }

    /// Adds a character at `position`. It is a kinematic capsule body that moves by `set_character_input`.
    /// `rotation` is kept as it is (the character does not turn by itself).
    pub fn add_character(&mut self, object: AssetUuid, settings: CharacterSettings, position: Vec3, rotation: Quat) {
        let controller = CharacterController::new(object, settings, position);
        let mut shape = controller.collider();

        shape.rotation = Quat::IDENTITY;
        self.add_body(object, BodyParams { kind: BodyKind::Kinematic, ..Default::default() }, position, rotation, vec![shape]);
        self.characters.push(SimCharacter { body: self.bodies.len() - 1, controller, wish: Vec3::ZERO, jump: None });
    }

    /// Tells a character how fast to walk (only x and z count) and, if given, to jump with this upward speed.
    /// The walking speed stays until it is changed. A jump happens once, if the character is on the ground. False if
    /// there is no such character.
    pub fn set_character_input(&mut self, object: &AssetUuid, wish_velocity: Vec3, jump_speed: Option<f32>) -> bool {
        let Some(character) = self.characters.iter_mut().find(|character| self.bodies[character.body].object == *object) else {
            return false;
        };

        character.wish = Vec3::new(wish_velocity.x, 0.0, wish_velocity.z);

        if jump_speed.is_some() {
            character.jump = jump_speed;
        }

        true
    }

    /// The objects that are characters.
    pub fn characters(&self) -> Vec<AssetUuid> {
        self.characters.iter().map(|character| self.bodies[character.body].object).collect()
    }

    /// Is this character standing on the ground? None if it is not a character.
    pub fn character_grounded(&self, object: &AssetUuid) -> Option<bool> {
        self.characters.iter().find(|character| self.bodies[character.body].object == *object).map(|character| character.controller.grounded())
    }

    fn index_of(&self, object: &AssetUuid) -> Option<usize> {
        self.bodies.iter().position(|body| body.object == *object)
    }

    /// Adds a joint. False if one of the objects has no body in the world (or both are the same).
    /// A joint to the world keeps the point `anchor_b` where it is in the world.
    pub fn add_joint(&mut self, params: JointParams) -> bool {
        let Some(a) = self.index_of(&params.a) else {
            return false;
        };
        let b = match params.b {
            Some(other) => match self.index_of(&other) {
                Some(index) if index != a => index,
                _ => return false,
            },
            None => {
                // The world: a body that never moves, at the origin, not turned, so anchors on it are world points.
                self.bodies.push(SimBody {
                    object: params.a,
                    kind: BodyKind::Static,
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    velocity: Vec3::ZERO,
                    angular_velocity: Vec3::ZERO,
                    inverse_mass: 0.0,
                    inverse_inertia: Mat3::ZERO,
                    gravity_scale: 0.0,
                    linear_damping: 0.0,
                    angular_damping: 0.0,
                    plane: None,
                    colliders: Vec::new(),
                });
                self.bodies.len() - 1
            }
        };
        let axis = if params.axis.length_squared() > 1e-10 { params.axis.normalize() } else { Vec3::Y };
        let world_axis = self.bodies[a].rotation * axis;
        let mut joint = SimJoint {
            a,
            b,
            kind: params.kind,
            anchor_a: params.anchor_a,
            anchor_b: params.anchor_b,
            axis_a: axis,
            axis_b: self.bodies[b].rotation.inverse() * world_axis,
            relative: self.bodies[a].rotation.inverse() * self.bodies[b].rotation,
            slide_start: 0.0,
            use_limits: params.use_limits,
            lower: params.lower,
            upper: params.upper,
            stiffness: params.stiffness.max(0.0),
            damping: params.damping.max(0.0),
            rest_length: params.rest_length.max(0.0),
        };

        joint.slide_start = slide_position(&self.bodies[a], &self.bodies[b], &joint);

        if !params.collide_connected {
            self.no_collide.insert((a.min(b), a.max(b)));
        }

        self.joints.push(joint);
        true
    }

    fn body(&self, object: &AssetUuid) -> Option<&SimBody> {
        self.bodies.iter().find(|body| body.object == *object)
    }

    /// Where the body is. A 2D body is reported at its own Z.
    pub fn body_position(&self, object: &AssetUuid) -> Option<Vec3> {
        self.body(object).map(reported)
    }

    pub fn rotation(&self, object: &AssetUuid) -> Option<Quat> {
        self.body(object).map(|body| body.rotation)
    }

    pub fn velocity(&self, object: &AssetUuid) -> Option<Vec3> {
        self.body(object).map(|body| body.velocity)
    }

    /// Radians per second around the world axes.
    pub fn angular_velocity(&self, object: &AssetUuid) -> Option<Vec3> {
        self.body(object).map(|body| body.angular_velocity)
    }

    /// Sets the velocity of a body (for a kinematic body this is how it moves). False if there is no such body.
    pub fn set_velocity(&mut self, object: &AssetUuid, velocity: Vec3) -> bool {
        match self.bodies.iter_mut().find(|body| body.object == *object) {
            Some(body) => {
                body.velocity = velocity;
                true
            }
            None => false,
        }
    }

    /// Sets how fast a body spins (radians per second around the world axes). Bodies that can't turn ignore it.
    pub fn set_angular_velocity(&mut self, object: &AssetUuid, angular_velocity: Vec3) -> bool {
        match self.bodies.iter_mut().find(|body| body.object == *object) {
            Some(body) => {
                body.angular_velocity = if body.kind == BodyKind::Dynamic && body.inverse_inertia != Mat3::ZERO { angular_velocity } else { Vec3::ZERO };
                true
            }
            None => false,
        }
    }

    /// A sudden push: changes the velocity by `impulse / mass`. Does nothing to bodies that aren't dynamic.
    pub fn add_impulse(&mut self, object: &AssetUuid, impulse: Vec3) -> bool {
        match self.bodies.iter_mut().find(|body| body.object == *object) {
            Some(body) => {
                body.velocity += impulse * body.inverse_mass;
                true
            }
            None => false,
        }
    }

    /// Where every body that can move is now (static bodies never move, so they are not listed).
    pub fn positions(&self) -> Vec<(AssetUuid, Vec3)> {
        self.bodies.iter().filter(|body| body.kind != BodyKind::Static).map(|body| (body.object, reported(body))).collect()
    }

    /// Position and turn of every body that can move.
    pub fn poses(&self) -> Vec<(AssetUuid, Vec3, Quat)> {
        self.bodies.iter().filter(|body| body.kind != BodyKind::Static).map(|body| (body.object, reported(body), body.rotation)).collect()
    }

    /// Every collider, where it is now.
    pub fn colliders(&self) -> Vec<WorldCollider> {
        let mut all = Vec::new();

        for body in &self.bodies {
            for collider in &body.colliders {
                let (position, rotation) = body.collider_pose(collider);

                all.push(WorldCollider { position, rotation, ..collider.shape.clone() });
            }
        }

        all
    }

    /// The first collider a ray hits right now.
    pub fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32, include_triggers: bool) -> Option<RayHit> {
        raycast(&self.colliders(), origin, direction, max_distance, include_triggers)
    }

    /// Like `step`, and also lists everything that is touching or inside a trigger after the step.
    pub fn step_report(&mut self, dt: f32) -> StepReport {
        let events = self.step(dt);
        let list = |pairs: &HashSet<Pair>| {
            let mut sorted: Vec<&Pair> = pairs.iter().collect();

            sorted.sort();
            sorted.into_iter().map(|pair| (self.bodies[pair.0].object, self.bodies[pair.1].object)).collect::<Vec<_>>()
        };

        StepReport { touching: list(&self.touching), in_triggers: list(&self.inside_triggers), events }
    }

    /// Puts a body somewhere else, and turns it if `rotation` is given. Speeds are kept. For a 2D body the Z is its
    /// own (given back when positions are read). For a character the controller is moved too. False if there is no such body.
    pub fn teleport(&mut self, object: &AssetUuid, position: Vec3, rotation: Option<Quat>) -> bool {
        let Some(index) = self.index_of(object) else {
            return false;
        };
        let body = &mut self.bodies[index];

        match body.plane {
            Some(_) => {
                body.plane = Some(position.z);
                body.position = Vec3::new(position.x, position.y, 0.0);
            }
            None => body.position = position,
        }

        if let Some(turn) = rotation {
            body.rotation = turn;
        }

        if let Some(character) = self.characters.iter_mut().find(|character| character.body == index) {
            character.controller.set_position(position);
        }

        true
    }

    /// Moves time forward by `dt` seconds and returns what started or stopped touching.
    pub fn step(&mut self, dt: f32) -> Vec<PhysicsEvent> {
        if dt <= 0.0 {
            return Vec::new();
        }

        self.move_characters(dt);

        let substeps = self.settings.substeps.max(1);
        let small = dt / substeps as f32;
        let mut touching_now = HashSet::new();

        for _ in 0..substeps {
            self.apply_springs(small);
            self.integrate(small);
            self.solve(small, &mut touching_now);
            self.lock_planes();
        }

        let inside_now = self.trigger_overlaps();
        let mut events = self.changes(&self.touching, &touching_now, PhysicsEventKind::CollisionEnter, PhysicsEventKind::CollisionExit);

        events.extend(self.changes(&self.inside_triggers, &inside_now, PhysicsEventKind::TriggerEnter, PhysicsEventKind::TriggerExit));
        self.touching = touching_now;
        self.inside_triggers = inside_now;

        events
    }

    /// Walks every character for this step, then puts its capsule where the controller ended up.
    fn move_characters(&mut self, dt: f32) {
        for index in 0..self.characters.len() {
            let colliders = self.colliders();
            let gravity = self.settings.gravity.y;
            let character = &mut self.characters[index];

            if let Some(speed) = character.jump.take() {
                character.controller.jump(speed);
            }

            character.controller.step(&colliders, character.wish, gravity, dt);

            let (body, position) = (character.body, character.controller.position());

            self.bodies[body].position = position;
            self.bodies[body].velocity = Vec3::ZERO;
        }
    }

    fn changes(&self, before: &HashSet<Pair>, now: &HashSet<Pair>, enter: PhysicsEventKind, exit: PhysicsEventKind) -> Vec<PhysicsEvent> {
        let event = |kind: PhysicsEventKind, pair: &Pair| PhysicsEvent { kind, a: self.bodies[pair.0].object, b: self.bodies[pair.1].object };
        let mut entered: Vec<&Pair> = now.difference(before).collect();
        let mut left: Vec<&Pair> = before.difference(now).collect();

        // A set has no order, so sort to give the same events in the same order every time.
        entered.sort();
        left.sort();

        entered.into_iter().map(|pair| event(enter, pair)).chain(left.into_iter().map(|pair| event(exit, pair))).collect()
    }

    /// Gravity, damping, moving and turning.
    fn integrate(&mut self, small: f32) {
        let gravity = self.settings.gravity;

        for body in &mut self.bodies {
            match body.kind {
                BodyKind::Dynamic => {
                    body.velocity += gravity * body.gravity_scale * small;
                    body.velocity /= 1.0 + small * body.linear_damping;
                    body.angular_velocity /= 1.0 + small * body.angular_damping;
                    body.position += body.velocity * small;

                    if body.angular_velocity.length_squared() > 0.0 {
                        let spin = Quat::from_xyzw(body.angular_velocity.x, body.angular_velocity.y, body.angular_velocity.z, 0.0) * body.rotation;

                        body.rotation = (body.rotation + spin * (0.5 * small)).normalize();
                    }
                }
                BodyKind::Kinematic => body.position += body.velocity * small,
                BodyKind::Static => {}
            }
        }
    }

    /// Keeps 2D bodies in their plane: no moving along Z and no turning around X or Y.
    fn lock_planes(&mut self) {
        for body in &mut self.bodies {
            if body.plane.is_some() {
                body.velocity.z = 0.0;
                body.position.z = 0.0;
                body.angular_velocity.x = 0.0;
                body.angular_velocity.y = 0.0;
            }
        }
    }

    /// Springs pull (or push) their two anchor points toward `rest_length` apart.
    fn apply_springs(&mut self, small: f32) {
        for index in 0..self.joints.len() {
            let joint = self.joints[index];

            if joint.kind != JointKind::Spring || (joint.stiffness <= 0.0 && joint.damping <= 0.0) {
                continue;
            }

            let (a, b) = two_bodies(&mut self.bodies, joint.a, joint.b);
            let (point_a, point_b) = anchor_points(a, b, &joint);
            let between = point_b - point_a;
            let length = between.length();

            if length < 1e-6 {
                continue;
            }

            let direction = between / length;
            let (arm_a, arm_b) = (point_a - a.position, point_b - b.position);
            let closing = ((b.velocity + b.angular_velocity.cross(arm_b)) - (a.velocity + a.angular_velocity.cross(arm_a))).dot(direction);
            // The force on b along the line: pulls back when stretched, and slows the movement.
            let force = -joint.stiffness * (length - joint.rest_length) - joint.damping * closing;
            let (inverse_a, inverse_b) = (a.world_inverse_inertia(), b.world_inverse_inertia());

            push_arms(a, b, arm_a, arm_b, direction * (force * small), inverse_a, inverse_b);
        }
    }

    /// Holds the joints: each kind removes some of the ways the two bodies could move apart.
    fn solve_joints(&mut self, small: f32) {
        for index in 0..self.joints.len() {
            let joint = self.joints[index];
            let (a, b) = two_bodies(&mut self.bodies, joint.a, joint.b);

            match joint.kind {
                JointKind::Fixed => {
                    hold_point(a, b, &joint, small, None);
                    hold_turn(a, b, &joint, small);
                }
                JointKind::Ball => hold_point(a, b, &joint, small, None),
                JointKind::Hinge => {
                    hold_point(a, b, &joint, small, None);
                    hold_axis(a, b, &joint, small);
                    limit_hinge(a, b, &joint, small);
                }
                JointKind::Slider => {
                    let axis = a.rotation * joint.axis_a;

                    hold_point(a, b, &joint, small, Some(axis));
                    hold_turn(a, b, &joint, small);
                    limit_slider(a, b, &joint, small);
                }
                JointKind::Spring => {}
            }
        }
    }

    /// Pushes touching solid shapes apart and fixes their velocities at every contact point.
    fn solve(&mut self, small: f32, touching: &mut HashSet<Pair>) {
        let count = self.bodies.len();
        let mut states: HashMap<(usize, usize, usize, usize, usize), ContactState> = HashMap::new();

        for _ in 0..self.settings.iterations.max(1) {
            self.lock_planes();
            self.solve_joints(small);

            for i in 0..count {
                for j in (i + 1)..count {
                    let (inverse_a, inverse_b) = (self.bodies[i].inverse_mass, self.bodies[j].inverse_mass);
                    let total = inverse_a + inverse_b;

                    // Two things that can't be pushed (static or kinematic) never need fixing.
                    if total <= 0.0 || self.no_collide.contains(&(i, j)) {
                        continue;
                    }

                    for ci in 0..self.bodies[i].colliders.len() {
                        for cj in 0..self.bodies[j].colliders.len() {
                            let (a, b, friction, bounciness, solid) = {
                                let (first, second) = (&self.bodies[i].colliders[ci], &self.bodies[j].colliders[cj]);

                                (
                                    self.bodies[i].convex(first),
                                    self.bodies[j].convex(second),
                                    (first.shape.friction * second.shape.friction).max(0.0).sqrt(),
                                    first.shape.bounciness.max(second.shape.bounciness),
                                    !first.shape.trigger && !second.shape.trigger,
                                )
                            };

                            if !solid || (a.center() - b.center()).length() > a.bounding_radius() + b.bounding_radius() {
                                continue;
                            }

                            let Some(found) = penetration(&a, &b) else {
                                continue;
                            };
                            let normal = found.normal;
                            let points = contacts(&a, &b, normal, found.depth);

                            touching.insert((i, j));

                            let (left, right) = self.bodies.split_at_mut(j);
                            let (first, second) = (&mut left[i], &mut right[0]);

                            // Push apart, the lighter one more. A little overlap is left so contacts don't flicker.
                            let correction = (found.depth - 0.001).max(0.0);

                            first.position -= normal * correction * (inverse_a / total);
                            second.position += normal * correction * (inverse_b / total);

                            let (world_a, world_b) = (first.world_inverse_inertia(), second.world_inverse_inertia());

                            for (index, contact) in points.iter().enumerate() {
                                let arm_a = contact.point - first.position;
                                let arm_b = contact.point - second.position;
                                let velocity_at = |first: &SimBody, second: &SimBody| {
                                    (second.velocity + second.angular_velocity.cross(arm_b)) - (first.velocity + first.angular_velocity.cross(arm_a))
                                };
                                // How little the contact point moves for a push along `direction`: 1 / the effective mass.
                                let stiffness = |direction: Vec3| {
                                    total + direction.dot((world_a * arm_a.cross(direction)).cross(arm_a) + (world_b * arm_b.cross(direction)).cross(arm_b))
                                };

                                let approach = velocity_at(first, second).dot(normal);
                                let state = states.entry((i, j, ci, cj, index)).or_insert_with(|| ContactState {
                                    pressed: 0.0,
                                    slid: Vec3::ZERO,
                                    // Bounce only for a real hit, so resting things don't jitter.
                                    bounce: if -approach > 1.0 { bounciness * -approach } else { 0.0 },
                                });

                                // The normal impulse, added up over the iterations and never pulling the bodies together.
                                let wanted = (-approach + state.bounce) / stiffness(normal);
                                let pressed = (state.pressed + wanted).max(0.0);
                                let applied = pressed - state.pressed;

                                state.pressed = pressed;
                                push(first, second, contact.point, normal * applied, world_a, world_b);

                                // Friction: slow the sliding, but never more than friction * how hard they are pressed.
                                let relative = velocity_at(first, second);
                                let sliding = relative - normal * relative.dot(normal);
                                let speed = sliding.length();

                                if speed > 1e-6 {
                                    let direction = sliding / speed;
                                    let limit = friction * state.pressed;
                                    let mut after = state.slid - direction * (speed / stiffness(direction));

                                    if after.length() > limit {
                                        after = after.normalize_or_zero() * limit;
                                    }

                                    let change = after - state.slid;

                                    state.slid = after;
                                    push(first, second, contact.point, change, world_a, world_b);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Which bodies are inside which triggers right now (at least one of the two must be able to move,
    /// or be kinematic, like in most engines).
    fn trigger_overlaps(&self) -> HashSet<Pair> {
        let mut inside = HashSet::new();

        for i in 0..self.bodies.len() {
            for j in (i + 1)..self.bodies.len() {
                if self.bodies[i].kind == BodyKind::Static && self.bodies[j].kind == BodyKind::Static {
                    continue;
                }

                'pair: for first in &self.bodies[i].colliders {
                    for second in &self.bodies[j].colliders {
                        if !first.shape.trigger && !second.shape.trigger {
                            continue;
                        }

                        let (a, b) = (self.bodies[i].convex(first), self.bodies[j].convex(second));

                        if (a.center() - b.center()).length() <= a.bounding_radius() + b.bounding_radius() && overlaps(&a, &b) {
                            inside.insert((i, j));
                            break 'pair;
                        }
                    }
                }
            }
        }

        inside
    }
}

/// Two different bodies of the list, both changeable.
fn two_bodies(bodies: &mut [SimBody], first: usize, second: usize) -> (&mut SimBody, &mut SimBody) {
    if first < second {
        let (left, right) = bodies.split_at_mut(second);

        (&mut left[first], &mut right[0])
    } else {
        let (left, right) = bodies.split_at_mut(first);

        (&mut right[0], &mut left[second])
    }
}

/// The matrix that turns a vector into the cross product with `r`: `skew(r) * v == r.cross(v)`.
fn skew(r: Vec3) -> Mat3 {
    Mat3::from_cols(Vec3::new(0.0, r.z, -r.y), Vec3::new(-r.z, 0.0, r.x), Vec3::new(r.y, -r.x, 0.0))
}

/// Where the joint's two anchor points are in the world right now.
fn anchor_points(a: &SimBody, b: &SimBody, joint: &SimJoint) -> (Vec3, Vec3) {
    (a.position + a.rotation * joint.anchor_a, b.position + b.rotation * joint.anchor_b)
}

/// How far b is from a along the joint axis.
fn slide_position(a: &SimBody, b: &SimBody, joint: &SimJoint) -> f32 {
    let (point_a, point_b) = anchor_points(a, b, joint);

    (point_b - point_a).dot(a.rotation * joint.axis_a)
}

/// Like `push`, for a push where each body has its own arm (the anchors are not exactly together).
fn push_arms(a: &mut SimBody, b: &mut SimBody, arm_a: Vec3, arm_b: Vec3, impulse: Vec3, inverse_a: Mat3, inverse_b: Mat3) {
    a.velocity -= impulse * a.inverse_mass;
    a.angular_velocity -= inverse_a * arm_a.cross(impulse);
    b.velocity += impulse * b.inverse_mass;
    b.angular_velocity += inverse_b * arm_b.cross(impulse);
}

/// Keeps the two anchor points together. With `free_axis` they may slide along that axis.
fn hold_point(a: &mut SimBody, b: &mut SimBody, joint: &SimJoint, small: f32, free_axis: Option<Vec3>) {
    let (point_a, point_b) = anchor_points(a, b, joint);
    let (arm_a, arm_b) = (point_a - a.position, point_b - b.position);
    let (inverse_a, inverse_b) = (a.world_inverse_inertia(), b.world_inverse_inertia());
    // How much the anchors move apart for a push: the inverse of the "effective mass" in each direction.
    let stiffness = Mat3::from_diagonal(Vec3::splat(a.inverse_mass + b.inverse_mass)) - skew(arm_a) * inverse_a * skew(arm_a) - skew(arm_b) * inverse_b * skew(arm_b);

    if stiffness.determinant().abs() < 1e-12 {
        return;
    }

    let mut error = point_b - point_a;
    let mut relative = (b.velocity + b.angular_velocity.cross(arm_b)) - (a.velocity + a.angular_velocity.cross(arm_a));

    if let Some(axis) = free_axis {
        error -= axis * error.dot(axis);
        relative -= axis * relative.dot(axis);
    }

    // Close the gap a bit each step (not all at once, that makes things bounce).
    let correction = (error * (JOINT_BETA / small)).clamp_length_max(10.0);
    let mut impulse = stiffness.inverse() * (-relative - correction);

    if let Some(axis) = free_axis {
        impulse -= axis * impulse.dot(axis);
    }

    push_arms(a, b, arm_a, arm_b, impulse, inverse_a, inverse_b);
}

/// Keeps b turned the same way compared to a as when the joint was made (all three ways of turning).
fn hold_turn(a: &mut SimBody, b: &mut SimBody, joint: &SimJoint, small: f32) {
    let wanted = a.rotation * joint.relative;
    let mut difference = b.rotation * wanted.inverse();

    if difference.w < 0.0 {
        difference = -difference;
    }

    let error = Vec3::new(difference.x, difference.y, difference.z) * 2.0;
    let (inverse_a, inverse_b) = (a.world_inverse_inertia(), b.world_inverse_inertia());
    let stiffness = inverse_a + inverse_b;

    if stiffness.determinant().abs() < 1e-12 {
        return;
    }

    let relative = b.angular_velocity - a.angular_velocity;
    let correction = (error * (JOINT_BETA / small)).clamp_length_max(10.0);
    let impulse = stiffness.inverse() * (-relative - correction);

    a.angular_velocity -= inverse_a * impulse;
    b.angular_velocity += inverse_b * impulse;
}

/// Keeps the two hinge axes pointing the same way, so the bodies can only turn around the axis.
fn hold_axis(a: &mut SimBody, b: &mut SimBody, joint: &SimJoint, small: f32) {
    let axis_a = a.rotation * joint.axis_a;
    let axis_b = b.rotation * joint.axis_b;
    let error = axis_a.cross(axis_b);
    let (inverse_a, inverse_b) = (a.world_inverse_inertia(), b.world_inverse_inertia());
    let stiffness = inverse_a + inverse_b;

    if stiffness.determinant().abs() < 1e-12 {
        return;
    }

    // Turning around the axis itself is allowed, so that part is left out.
    let relative = b.angular_velocity - a.angular_velocity;
    let across = relative - axis_a * relative.dot(axis_a);
    let correction = (error * (JOINT_BETA / small)).clamp_length_max(10.0);
    let mut impulse = stiffness.inverse() * (-across - correction);

    impulse -= axis_a * impulse.dot(axis_a);
    a.angular_velocity -= inverse_a * impulse;
    b.angular_velocity += inverse_b * impulse;
}

/// How far a hinge is turned from where it was made, in radians around its axis (-PI to PI).
fn hinge_angle(a: &SimBody, b: &SimBody, joint: &SimJoint) -> f32 {
    let turned = (a.rotation.inverse() * b.rotation) * joint.relative.inverse();
    let mut angle = 2.0 * Vec3::new(turned.x, turned.y, turned.z).dot(joint.axis_a).atan2(turned.w);

    if angle > PI {
        angle -= 2.0 * PI;
    } else if angle < -PI {
        angle += 2.0 * PI;
    }

    angle
}

/// Stops a hinge at its lowest and highest angle.
fn limit_hinge(a: &mut SimBody, b: &mut SimBody, joint: &SimJoint, small: f32) {
    if !joint.use_limits {
        return;
    }

    let angle = hinge_angle(a, b, joint);
    let (too_low, too_high) = (angle < joint.lower, angle > joint.upper);

    if !too_low && !too_high {
        return;
    }

    let axis = a.rotation * joint.axis_a;
    let (inverse_a, inverse_b) = (a.world_inverse_inertia(), b.world_inverse_inertia());
    let stiffness = axis.dot((inverse_a + inverse_b) * axis);

    if stiffness < 1e-9 {
        return;
    }

    let error = if too_low { angle - joint.lower } else { angle - joint.upper };
    let relative = (b.angular_velocity - a.angular_velocity).dot(axis);
    let mut push_strength = (-relative - JOINT_BETA / small * error) / stiffness;

    // A limit only pushes back, it never pulls.
    push_strength = if too_low { push_strength.max(0.0) } else { push_strength.min(0.0) };

    let impulse = axis * push_strength;

    a.angular_velocity -= inverse_a * impulse;
    b.angular_velocity += inverse_b * impulse;
}

/// Stops a slider at its lowest and highest position (measured from where it was made).
fn limit_slider(a: &mut SimBody, b: &mut SimBody, joint: &SimJoint, small: f32) {
    if !joint.use_limits {
        return;
    }

    let slide = slide_position(a, b, joint) - joint.slide_start;
    let (too_low, too_high) = (slide < joint.lower, slide > joint.upper);

    if !too_low && !too_high {
        return;
    }

    let axis = a.rotation * joint.axis_a;
    let (point_a, point_b) = anchor_points(a, b, joint);
    let (arm_a, arm_b) = (point_a - a.position, point_b - b.position);
    let (inverse_a, inverse_b) = (a.world_inverse_inertia(), b.world_inverse_inertia());
    let stiffness = a.inverse_mass + b.inverse_mass + axis.dot((inverse_a * arm_a.cross(axis)).cross(arm_a) + (inverse_b * arm_b.cross(axis)).cross(arm_b));

    if stiffness < 1e-9 {
        return;
    }

    let error = if too_low { slide - joint.lower } else { slide - joint.upper };
    let relative = ((b.velocity + b.angular_velocity.cross(arm_b)) - (a.velocity + a.angular_velocity.cross(arm_a))).dot(axis);
    let mut push_strength = (-relative - JOINT_BETA / small * error) / stiffness;

    push_strength = if too_low { push_strength.max(0.0) } else { push_strength.min(0.0) };
    push_arms(a, b, arm_a, arm_b, axis * push_strength, inverse_a, inverse_b);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ColliderShape;
    use crate::identity::{IdController, IdRegistryModel};
    use crate::scene::{ObjectPreset, SceneController};
    use glam::Quat;

    const FRAME: f32 = 1.0 / 60.0;

    fn id() -> AssetUuid {
        IdController.new_uuid(&mut IdRegistryModel::default())
    }

    fn collider(shape: ColliderShape, position: Vec3) -> WorldCollider {
        WorldCollider {
            object: id(),
            shape,
            position,
            rotation: Quat::IDENTITY,
            size: Vec3::ONE,
            radius: 0.5,
            height: 2.0,
            sides: 6,
            trigger: false,
            friction: 0.5,
            bounciness: 0.0,
        }
    }

    fn add(world: &mut PhysicsWorld, params: BodyParams, position: Vec3, mut shape: WorldCollider) -> AssetUuid {
        let object = id();

        shape.object = object;
        shape.position = position;
        world.add_body(object, params, position, Quat::IDENTITY, vec![shape]);
        object
    }

    fn dynamic() -> BodyParams {
        BodyParams::default()
    }

    fn immovable(kind: BodyKind) -> BodyParams {
        BodyParams { kind, ..Default::default() }
    }

    /// A wide static floor whose top is at y = 0.
    fn floor(world: &mut PhysicsWorld, friction: f32) -> AssetUuid {
        let shape = WorldCollider { size: Vec3::new(20.0, 1.0, 20.0), friction, ..collider(ColliderShape::Box, Vec3::ZERO) };

        add(world, immovable(BodyKind::Static), Vec3::new(0.0, -0.5, 0.0), shape)
    }

    fn run(world: &mut PhysicsWorld, seconds: f32) -> Vec<PhysicsEvent> {
        let mut events = Vec::new();

        for _ in 0..(seconds / FRAME).round() as usize {
            events.extend(world.step(FRAME));
        }

        events
    }

    fn near(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn a_body_in_the_air_falls_with_gravity() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 5.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        run(&mut world, 1.0);

        assert!(near(world.velocity(&ball).unwrap().y, -9.81, 0.02));
        assert!(near(world.body_position(&ball).unwrap().y, 5.0 - 4.905, 0.1));
    }

    #[test]
    fn gravity_scale_and_damping_change_the_fall() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let floating = add(&mut world, BodyParams { gravity_scale: 0.0, ..dynamic() }, Vec3::new(0.0, 5.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));
        let heavy = add(&mut world, BodyParams { gravity_scale: 2.0, ..dynamic() }, Vec3::new(4.0, 5.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));
        let slowed = add(&mut world, BodyParams { linear_damping: 5.0, ..dynamic() }, Vec3::new(8.0, 5.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        run(&mut world, 1.0);

        assert_eq!(world.velocity(&floating).unwrap(), Vec3::ZERO);
        assert!(near(world.velocity(&heavy).unwrap().y, -19.62, 0.05));
        assert!(world.velocity(&slowed).unwrap().y > -3.0);
    }

    #[test]
    fn a_ball_lands_on_the_floor_and_comes_to_rest_on_top_of_it() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let ground = floor(&mut world, 0.5);
        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 3.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        run(&mut world, 3.0);

        let position = world.body_position(&ball).unwrap();

        assert!(near(position.y, 0.5, 0.02), "rests at {}", position.y);
        assert!(world.velocity(&ball).unwrap().length() < 0.1);
        assert_eq!(world.body_position(&ground).unwrap(), Vec3::new(0.0, -0.5, 0.0));
    }

    #[test]
    fn a_bouncy_ball_comes_back_up_with_most_of_its_speed() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let shape = WorldCollider { bounciness: 0.8, ..collider(ColliderShape::Sphere, Vec3::ZERO) };
        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 3.0, 0.0), shape);
        let mut best_up: f32 = 0.0;

        for _ in 0..120 {
            world.step(FRAME);
            best_up = best_up.max(world.velocity(&ball).unwrap().y);
        }

        // It hits at sqrt(2 * 9.81 * 2.5) = 7.0, so it leaves at about 0.8 * 7.0 = 5.6.
        assert!(best_up > 4.5 && best_up < 6.5, "bounced up at {best_up}");
    }

    #[test]
    fn a_kinematic_body_ignores_gravity_and_carries_what_lands_on_it() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let platform_shape = WorldCollider { size: Vec3::new(4.0, 1.0, 4.0), ..collider(ColliderShape::Box, Vec3::ZERO) };
        let platform = add(&mut world, immovable(BodyKind::Kinematic), Vec3::ZERO, platform_shape);
        let crate_box = add(&mut world, dynamic(), Vec3::new(0.0, 2.0, 0.0), collider(ColliderShape::Box, Vec3::ZERO));

        run(&mut world, 2.0);

        assert_eq!(world.body_position(&platform).unwrap(), Vec3::ZERO);
        assert!(near(world.body_position(&crate_box).unwrap().y, 1.0, 0.03)); // 0.5 platform top + 0.5 half crate

        // Move the platform sideways: it goes where its velocity says, whatever is on it.
        world.set_velocity(&platform, Vec3::new(1.0, 0.0, 0.0));
        run(&mut world, 1.0);

        assert!(near(world.body_position(&platform).unwrap().x, 1.0, 0.05));
        assert!(world.body_position(&crate_box).unwrap().x > 0.5, "friction carries the crate along");
    }

    #[test]
    fn a_heavy_body_does_not_move_a_static_one() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let ground = floor(&mut world, 0.5);

        add(&mut world, BodyParams { mass: 1000.0, ..dynamic() }, Vec3::new(0.0, 4.0, 0.0), collider(ColliderShape::Box, Vec3::ZERO));
        run(&mut world, 2.0);

        assert_eq!(world.body_position(&ground).unwrap(), Vec3::new(0.0, -0.5, 0.0));
        assert!(world.positions().iter().all(|(object, _)| *object != ground), "static bodies are not listed");
    }

    #[test]
    fn two_equal_balls_hitting_head_on_swap_their_speeds() {
        let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
        let shape = WorldCollider { bounciness: 1.0, ..collider(ColliderShape::Sphere, Vec3::ZERO) };
        let moving = add(&mut world, dynamic(), Vec3::new(-2.0, 0.0, 0.0), shape.clone());
        let resting = add(&mut world, dynamic(), Vec3::ZERO, shape);

        world.set_velocity(&moving, Vec3::new(3.0, 0.0, 0.0));
        run(&mut world, 1.0);

        assert!(world.velocity(&moving).unwrap().x.abs() < 0.2, "{:?}", world.velocity(&moving));
        assert!(near(world.velocity(&resting).unwrap().x, 3.0, 0.2), "{:?}", world.velocity(&resting));
    }

    #[test]
    fn a_light_body_is_pushed_more_than_a_heavy_one() {
        let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
        let light = add(&mut world, BodyParams { mass: 1.0, ..dynamic() }, Vec3::new(-0.9, 0.0, 0.0), collider(ColliderShape::Box, Vec3::ZERO));
        let heavy = add(&mut world, BodyParams { mass: 9.0, ..dynamic() }, Vec3::new(0.0, 0.0, 0.0), collider(ColliderShape::Box, Vec3::ZERO));

        world.step(FRAME);

        let (light_moved, heavy_moved) = ((world.body_position(&light).unwrap().x + 0.9).abs(), world.body_position(&heavy).unwrap().x.abs());

        assert!(light_moved > heavy_moved * 5.0, "light {light_moved}, heavy {heavy_moved}");
    }

    #[test]
    fn friction_stops_a_sliding_box_and_no_friction_does_not() {
        for (friction, should_stop) in [(0.5, true), (0.0, false)] {
            let mut world = PhysicsWorld::new(PhysicsSettings::default());

            floor(&mut world, friction);

            let shape = WorldCollider { friction, ..collider(ColliderShape::Box, Vec3::ZERO) };
            let sliding = add(&mut world, dynamic(), Vec3::new(0.0, 0.5, 0.0), shape);

            world.set_velocity(&sliding, Vec3::new(3.0, 0.0, 0.0));
            run(&mut world, 2.0);

            let (speed, travelled) = (world.velocity(&sliding).unwrap().x, world.body_position(&sliding).unwrap().x);

            if should_stop {
                // It slows down by friction * g = 4.9 per second, so it stops after 3^2 / (2 * 4.9) = 0.92 m.
                assert!(speed.abs() < 0.05, "still moving at {speed}");
                assert!(near(travelled, 0.92, 0.25), "stopped after {travelled}");
            } else {
                assert!(near(speed, 3.0, 0.05), "slowed to {speed}");
            }
        }
    }

    #[test]
    fn two_boxes_stack_without_sinking_into_each_other() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let bottom = add(&mut world, dynamic(), Vec3::new(0.0, 0.5, 0.0), collider(ColliderShape::Box, Vec3::ZERO));
        let top = add(&mut world, dynamic(), Vec3::new(0.0, 1.6, 0.0), collider(ColliderShape::Box, Vec3::ZERO));

        run(&mut world, 3.0);

        assert!(near(world.body_position(&bottom).unwrap().y, 0.5, 0.03), "{:?}", world.body_position(&bottom));
        assert!(near(world.body_position(&top).unwrap().y, 1.5, 0.04), "{:?}", world.body_position(&top));
    }

    #[test]
    fn every_shape_lands_on_the_floor_and_stays_there() {
        for shape in [ColliderShape::Box, ColliderShape::Sphere, ColliderShape::Capsule, ColliderShape::Cylinder, ColliderShape::Prism] {
            let mut world = PhysicsWorld::new(PhysicsSettings::default());

            floor(&mut world, 0.5);

            let object = add(&mut world, dynamic(), Vec3::new(0.0, 4.0, 0.0), collider(shape, Vec3::ZERO));

            run(&mut world, 3.0);

            // Half the height of each shape standing on the floor.
            let rest = match shape {
                ColliderShape::Box | ColliderShape::Sphere => 0.5,
                _ => 1.0,
            };
            let height = world.body_position(&object).unwrap().y;

            assert!(near(height, rest, 0.03), "{shape:?} rests at {height}");
        }
    }

    #[test]
    fn a_trigger_is_not_solid_and_reports_when_something_goes_in_and_out() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let zone_shape = WorldCollider { size: Vec3::new(4.0, 2.0, 4.0), trigger: true, ..collider(ColliderShape::Box, Vec3::ZERO) };
        let zone = add(&mut world, immovable(BodyKind::Static), Vec3::new(0.0, 1.0, 0.0), zone_shape);
        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 4.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        let events = run(&mut world, 1.5);
        let kinds: Vec<PhysicsEventKind> = events.iter().map(|event| event.kind).collect();

        // It fell straight through (nothing pushed it) and the trigger noticed both ways.
        assert_eq!(kinds, vec![PhysicsEventKind::TriggerEnter, PhysicsEventKind::TriggerExit]);
        assert!(events.iter().all(|event| [event.a, event.b].contains(&zone) && [event.a, event.b].contains(&ball)));
        assert!(world.body_position(&ball).unwrap().y < 0.0, "the ball went right through");
    }

    #[test]
    fn landing_on_the_floor_reports_one_collision_enter() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let ground = floor(&mut world, 0.5);
        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 2.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));
        let events = run(&mut world, 3.0);
        let enters: Vec<&PhysicsEvent> = events.iter().filter(|event| event.kind == PhysicsEventKind::CollisionEnter).collect();

        assert!(!enters.is_empty());
        assert!(enters.iter().all(|event| [event.a, event.b].contains(&ground) && [event.a, event.b].contains(&ball)));
    }

    #[test]
    fn impulses_and_velocity_need_a_real_body() {
        let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
        let object = add(&mut world, BodyParams { mass: 2.0, ..dynamic() }, Vec3::ZERO, collider(ColliderShape::Sphere, Vec3::ZERO));
        let fixed = add(&mut world, immovable(BodyKind::Static), Vec3::new(9.0, 0.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        assert!(world.add_impulse(&object, Vec3::new(4.0, 0.0, 0.0)));
        assert_eq!(world.velocity(&object).unwrap(), Vec3::new(2.0, 0.0, 0.0)); // impulse / mass

        world.add_impulse(&fixed, Vec3::new(4.0, 0.0, 0.0));
        assert_eq!(world.velocity(&fixed).unwrap(), Vec3::ZERO);

        assert!(!world.set_velocity(&id(), Vec3::X));
        assert!(!world.add_impulse(&id(), Vec3::X));
        assert!(world.velocity(&id()).is_none());
    }

    #[test]
    fn a_world_built_from_a_scene_drops_the_physics_cube_onto_the_floor() {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let ground = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Floor, None).unwrap();
        let cube = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::PhysicsCube, None).unwrap();
        let sphere = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::PhysicsSphere, None).unwrap();
        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());

        run(&mut world, 3.0);

        let moved = world.positions();

        assert_eq!(moved.len(), 2, "the floor is static");
        assert!(near(world.body_position(&cube).unwrap().y, 0.5, 0.03));
        assert!(near(world.body_position(&sphere).unwrap().y, 0.5, 0.03));
        assert_eq!(world.body_position(&ground).unwrap(), Vec3::ZERO);
    }

    #[test]
    fn a_ray_can_be_shot_at_the_world_as_it_is_now() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 10.0, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        assert!(world.raycast(Vec3::new(0.0, 10.0, -5.0), Vec3::Z, 100.0, false).is_some());

        run(&mut world, 1.0);

        // The ball has fallen, so the same ray misses it now.
        assert!(world.raycast(Vec3::new(0.0, 10.0, -5.0), Vec3::Z, 100.0, false).is_none());
        assert_eq!(world.raycast(Vec3::new(0.0, world.body_position(&ball).unwrap().y, -5.0), Vec3::Z, 100.0, false).unwrap().object, ball);
    }

    // ----- turning -----

    fn add_rotated(world: &mut PhysicsWorld, params: BodyParams, position: Vec3, rotation: Quat, mut shape: WorldCollider) -> AssetUuid {
        let object = id();

        shape.object = object;
        shape.position = position;
        shape.rotation = rotation;
        world.add_body(object, params, position, rotation, vec![shape]);
        object
    }

    fn solid(shape: WorldCollider, offset: Vec3) -> SimCollider {
        SimCollider { shape, offset, rotation: Quat::IDENTITY }
    }

    #[test]
    fn a_cube_is_equally_hard_to_turn_around_every_axis_and_a_ball_is_easier() {
        let cube = inverse_inertia(&[solid(collider(ColliderShape::Box, Vec3::ZERO), Vec3::ZERO)], 1.0);
        let ball = inverse_inertia(&[solid(collider(ColliderShape::Sphere, Vec3::ZERO), Vec3::ZERO)], 2.0);

        // A cube of mass 1 and side 1 has an inertia of 1/6 (so 6 inverted), a ball of mass 2 and radius 0.5 has 0.4 * 2 * 0.25 = 0.2.
        for axis in 0..3 {
            assert!((cube.col(axis)[axis] - 6.0).abs() < 1e-3, "cube {cube:?}");
            assert!((ball.col(axis)[axis] - 5.0).abs() < 1e-3, "ball {ball:?}");
        }
    }

    #[test]
    fn colliders_far_from_the_middle_make_a_body_harder_to_turn() {
        let side = |x: f32| solid(collider(ColliderShape::Box, Vec3::ZERO), Vec3::new(x, 0.0, 0.0));
        let both = inverse_inertia(&[side(-1.0), side(1.0)], 1.0);

        // Turning around Y: each cube has a mass of 0.5, its own inertia 0.5 / 6 and 0.5 * 1^2 from being 1 away.
        let expected = 1.0 / (2.0 * (0.5 / 6.0 + 0.5));

        assert!((both.col(1)[1] - expected).abs() < 1e-3, "{both:?}");
        // Turning around X (the line the cubes sit on) is just their own inertia.
        assert!((both.col(0)[0] - 6.0).abs() < 1e-3);
    }

    #[test]
    fn a_tilted_box_falls_over_and_ends_up_lying_flat() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let tilt = Quat::from_rotation_z(30.0_f32.to_radians());
        let cube = add_rotated(&mut world, dynamic(), Vec3::new(0.0, 3.0, 0.0), tilt, collider(ColliderShape::Box, Vec3::ZERO));

        run(&mut world, 4.0);

        let up = world.rotation(&cube).unwrap() * Vec3::Y;

        assert!(up.y.abs() > 0.99, "still tilted: up is {up:?}");
        assert!(near(world.body_position(&cube).unwrap().y, 0.5, 0.05), "{:?}", world.body_position(&cube));
        assert!(world.angular_velocity(&cube).unwrap().length() < 0.2);
    }

    #[test]
    fn a_ball_that_slides_starts_to_roll() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 0.5, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        world.set_velocity(&ball, Vec3::new(3.0, 0.0, 0.0));
        run(&mut world, 1.5);

        // Friction turns sliding into rolling: the speed drops to 5/7 of the start and the spin matches it (speed / radius).
        let (speed, spin) = (world.velocity(&ball).unwrap().x, world.angular_velocity(&ball).unwrap().z);

        assert!(near(speed, 15.0 / 7.0, 0.3), "speed {speed}");
        assert!(near(spin, -speed / 0.5, 0.6), "spin {spin}");
    }

    #[test]
    fn a_hit_away_from_the_middle_makes_a_body_spin() {
        let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
        let target = add(&mut world, dynamic(), Vec3::ZERO, collider(ColliderShape::Box, Vec3::ZERO));
        let shot = add(&mut world, dynamic(), Vec3::new(-2.0, 0.4, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        world.set_velocity(&shot, Vec3::new(4.0, 0.0, 0.0));
        run(&mut world, 1.0);

        // The ball hits the left side above the middle, so the box is pushed right and tipped over to the right (around -Z).
        assert!(world.velocity(&target).unwrap().x > 0.5);
        assert!(world.angular_velocity(&target).unwrap().z < -0.1, "{:?}", world.angular_velocity(&target));
    }

    #[test]
    fn a_body_with_locked_rotation_never_turns() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let tilt = Quat::from_rotation_z(30.0_f32.to_radians());
        let locked = BodyParams { lock_rotation: true, ..dynamic() };
        let cube = add_rotated(&mut world, locked, Vec3::new(0.0, 3.0, 0.0), tilt, collider(ColliderShape::Box, Vec3::ZERO));

        run(&mut world, 3.0);

        assert!(world.rotation(&cube).unwrap().angle_between(tilt) < 1e-4);
        assert!(!world.set_angular_velocity(&id(), Vec3::Y), "unknown bodies are reported");
        world.set_angular_velocity(&cube, Vec3::Y);
        assert_eq!(world.angular_velocity(&cube).unwrap(), Vec3::ZERO);
    }

    #[test]
    fn a_spinning_body_turns_by_its_angular_velocity() {
        let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
        let params = BodyParams { angular_damping: 0.0, ..dynamic() };
        let wheel = add(&mut world, params, Vec3::ZERO, collider(ColliderShape::Box, Vec3::ZERO));

        // Half a turn around Y in one second.
        world.set_angular_velocity(&wheel, Vec3::new(0.0, std::f32::consts::PI, 0.0));
        run(&mut world, 1.0);

        let forward = world.rotation(&wheel).unwrap() * Vec3::Z;

        assert!(near(forward.z, -1.0, 0.03), "{forward:?}");
        assert!(world.rotation(&wheel).unwrap().is_normalized());
    }

    #[test]
    fn static_bodies_do_not_turn_and_poses_list_the_turn_of_the_others() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let ground = floor(&mut world, 0.5);
        let tilt = Quat::from_rotation_z(0.3);
        let cube = add_rotated(&mut world, dynamic(), Vec3::new(0.0, 5.0, 0.0), tilt, collider(ColliderShape::Box, Vec3::ZERO));

        world.set_angular_velocity(&ground, Vec3::Y);
        assert_eq!(world.angular_velocity(&ground).unwrap(), Vec3::ZERO);

        let poses = world.poses();

        assert_eq!(poses.len(), 1);
        assert_eq!(poses[0].0, cube);
        assert!(poses[0].2.angle_between(tilt) < 1e-5);
    }

    #[test]
    fn a_ray_hits_a_turned_body_where_it_really_is() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let turned = Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);

        add_rotated(&mut world, immovable(BodyKind::Static), Vec3::ZERO, turned, collider(ColliderShape::Box, Vec3::ZERO));

        // The corner of a unit box turned 45 degrees is 0.7071 from the middle.
        let hit = world.raycast(Vec3::new(0.0, 0.0, -5.0), Vec3::Z, 100.0, false).unwrap();

        assert!(near(hit.distance, 5.0 - 0.5_f32.sqrt(), 0.01));
    }

    // ----- joints -----

    fn joint(world: &mut PhysicsWorld, a: AssetUuid, b: Option<AssetUuid>, kind: JointKind, edit: impl FnOnce(&mut JointParams)) {
        let mut params = JointParams::new(a, b, kind);

        edit(&mut params);
        assert!(world.add_joint(params), "the joint was refused");
    }

    fn weight(world: &mut PhysicsWorld, position: Vec3) -> AssetUuid {
        add(world, dynamic(), position, collider(ColliderShape::Sphere, Vec3::ZERO))
    }

    #[test]
    fn a_ball_joint_to_the_world_makes_a_pendulum_that_keeps_its_length() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let bob = weight(&mut world, Vec3::new(1.0, 0.0, 0.0));

        // The anchor is 1 to the left of the ball, held at the origin of the world.
        joint(&mut world, bob, None, JointKind::Ball, |p| p.anchor_a = Vec3::new(-1.0, 0.0, 0.0));

        let mut lowest = 0.0_f32;

        for _ in 0..120 {
            world.step(FRAME);

            let position = world.body_position(&bob).unwrap();

            lowest = lowest.min(position.y);
            assert!(near(position.length(), 1.0, 0.05), "the string stretched: {position:?}");
        }

        assert!(lowest < -0.9, "it should swing down, lowest was {lowest}");
    }

    #[test]
    fn a_hinge_only_lets_a_body_swing_in_one_plane() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let door = weight(&mut world, Vec3::new(1.0, 0.0, 0.0));

        joint(&mut world, door, None, JointKind::Hinge, |p| {
            p.anchor_a = Vec3::new(-1.0, 0.0, 0.0);
            p.axis = Vec3::Z;
        });
        // A push sideways, along the hinge axis: the hinge must not let it go there.
        world.set_velocity(&door, Vec3::new(0.0, 0.0, 3.0));

        for _ in 0..120 {
            world.step(FRAME);

            let position = world.body_position(&door).unwrap();

            assert!(position.z.abs() < 0.08, "left the plane: {position:?}");
            assert!(near(position.length(), 1.0, 0.1), "{position:?}");
        }
    }

    #[test]
    fn a_hinge_with_limits_stops_the_swing() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let bob = weight(&mut world, Vec3::new(0.0, -1.0, 0.0));

        joint(&mut world, bob, None, JointKind::Hinge, |p| {
            p.anchor_a = Vec3::new(0.0, 1.0, 0.0);
            p.axis = Vec3::Z;
            p.use_limits = true;
            p.lower = -30.0_f32.to_radians();
            p.upper = 30.0_f32.to_radians();
        });
        world.set_velocity(&bob, Vec3::new(3.0, 0.0, 0.0));

        let mut farthest = 0.0_f32;

        for _ in 0..60 {
            world.step(FRAME);
            farthest = farthest.max(world.body_position(&bob).unwrap().x);
        }

        // Thirty degrees away from straight down is sin(30) = 0.5 to the side. It gets there but not much further.
        assert!(farthest > 0.3 && farthest < 0.6, "swung out to {farthest}");
    }

    #[test]
    fn a_fixed_joint_to_the_world_holds_a_body_in_the_air() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let held = weight(&mut world, Vec3::new(0.0, 5.0, 0.0));

        joint(&mut world, held, None, JointKind::Fixed, |p| p.anchor_b = Vec3::new(0.0, 5.0, 0.0));
        run(&mut world, 2.0);

        assert!(near(world.body_position(&held).unwrap().y, 5.0, 0.03), "{:?}", world.body_position(&held));
        assert!(world.rotation(&held).unwrap().angle_between(Quat::IDENTITY) < 0.02);
    }

    #[test]
    fn two_bodies_with_a_fixed_joint_move_as_one() {
        let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
        let first = weight(&mut world, Vec3::ZERO);
        let second = weight(&mut world, Vec3::new(3.0, 0.0, 0.0));

        // The anchor of the first is where the second is.
        joint(&mut world, first, Some(second), JointKind::Fixed, |p| p.anchor_a = Vec3::new(3.0, 0.0, 0.0));
        world.add_impulse(&first, Vec3::new(0.0, 2.0, 0.0));
        run(&mut world, 1.0);

        let gap = world.body_position(&second).unwrap() - world.body_position(&first).unwrap();

        assert!((gap - Vec3::new(3.0, 0.0, 0.0)).length() < 0.1, "the pair came apart: {gap:?}");
        assert!(world.body_position(&second).unwrap().y > 0.5, "the second one was dragged along");
        // Pushing one end of a rod up gives the pair a spin too, so they stay in line while turning.
        assert!(world.angular_velocity(&first).unwrap().length() > 0.0);
    }

    #[test]
    fn a_slider_only_moves_along_its_axis_and_stops_at_its_limits() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let drawer = weight(&mut world, Vec3::ZERO);

        joint(&mut world, drawer, None, JointKind::Slider, |p| {
            p.axis = Vec3::X;
            p.use_limits = true;
            p.lower = 0.0;
            p.upper = 1.0;
        });
        world.set_velocity(&drawer, Vec3::new(2.0, 0.0, 0.0));
        run(&mut world, 2.0);

        let position = world.body_position(&drawer).unwrap();

        // Gravity pulls it down and it slid right, but it only moved along X, and stopped at 1.
        assert!(position.y.abs() < 0.05 && position.z.abs() < 0.05, "{position:?}");
        assert!(position.x > 0.9 && position.x < 1.1, "{position:?}");
    }

    #[test]
    fn a_spring_settles_where_its_pull_balances_the_weight() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let hanging = weight(&mut world, Vec3::new(0.0, -1.0, 0.0));

        joint(&mut world, hanging, None, JointKind::Spring, |p| {
            p.stiffness = 50.0;
            p.damping = 2.0;
            p.rest_length = 1.0;
        });
        run(&mut world, 8.0);

        // It stretches by weight / stiffness = 9.81 / 50 = 0.196 beyond the rest length of 1.
        let rest = world.body_position(&hanging).unwrap().y;

        assert!(near(rest, -(1.0 + 9.81 / 50.0), 0.05), "settled at {rest}");
    }

    #[test]
    fn a_spring_without_strength_does_nothing_and_joined_bodies_do_not_collide_unless_asked() {
        for (collide, should_separate) in [(false, false), (true, true)] {
            let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
            let first = weight(&mut world, Vec3::ZERO);
            let second = weight(&mut world, Vec3::new(0.5, 0.0, 0.0));

            joint(&mut world, first, Some(second), JointKind::Spring, |p| p.collide_connected = collide);
            run(&mut world, 1.0);

            let gap = (world.body_position(&second).unwrap() - world.body_position(&first).unwrap()).length();

            if should_separate {
                assert!(gap > 0.95, "two overlapping balls should be pushed apart, gap {gap}");
            } else {
                assert!(near(gap, 0.5, 0.01), "joined bodies should not collide, gap {gap}");
            }
        }
    }

    #[test]
    fn a_joint_needs_bodies_that_exist_and_two_different_ones() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let body = weight(&mut world, Vec3::ZERO);

        assert!(!world.add_joint(JointParams::new(id(), None, JointKind::Ball)), "no such body");
        assert!(!world.add_joint(JointParams::new(body, Some(id()), JointKind::Ball)), "no such connected body");
        assert!(!world.add_joint(JointParams::new(body, Some(body), JointKind::Ball)), "a body can't join itself");
        assert!(world.add_joint(JointParams::new(body, None, JointKind::Ball)));
        assert_eq!(world.positions().len(), 1, "the hidden world body is not listed");
    }

    #[test]
    fn a_joint_in_the_scene_hangs_a_cube_from_a_point_in_the_world() {
        use crate::components::Joint3DData;
        use crate::scene::ComponentData;

        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let cube = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::PhysicsCube, None).unwrap();
        let rope = Joint3DData {
            kind: JointKind::Ball,
            anchor: crate::math::Vec3::new(0.0, 0.5, 0.0),
            connected_anchor: crate::math::Vec3::new(0.0, 5.5, 0.0),
            ..Default::default()
        };

        SceneController.add_component(&mut scene, &mut ids, &cube, ComponentData::Joint3D(rope)).unwrap();

        // The cube starts at y = 5 and its top is held at y = 5.5, so it hangs there instead of falling.
        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());

        run(&mut world, 2.0);

        let hold = world.body_position(&cube).unwrap() + world.rotation(&cube).unwrap() * Vec3::new(0.0, 0.5, 0.0);

        assert!((hold - Vec3::new(0.0, 5.5, 0.0)).length() < 0.05, "the top of the cube is at {hold:?}");
        assert!(world.body_position(&cube).unwrap().y > 4.0, "it fell");
    }

    // ----- characters -----

    fn walker(world: &mut PhysicsWorld, position: Vec3) -> AssetUuid {
        let object = id();

        world.add_character(object, CharacterSettings::default(), position, Quat::IDENTITY);
        object
    }

    #[test]
    fn a_character_lands_walks_and_jumps_in_the_world() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let hero = walker(&mut world, Vec3::new(0.0, 3.0, 0.0));

        run(&mut world, 2.0);
        assert!(near(world.body_position(&hero).unwrap().y, 1.0, 0.03), "{:?}", world.body_position(&hero));
        assert_eq!(world.character_grounded(&hero), Some(true));

        assert!(world.set_character_input(&hero, Vec3::new(3.0, 9.0, 0.0), None));
        run(&mut world, 1.0);
        assert!(near(world.body_position(&hero).unwrap().x, 3.0, 0.1), "only x and z count: {:?}", world.body_position(&hero));
        assert!(near(world.body_position(&hero).unwrap().y, 1.0, 0.03));

        world.set_character_input(&hero, Vec3::ZERO, Some(5.0));

        let mut highest = 0.0_f32;

        for _ in 0..30 {
            world.step(FRAME);
            highest = highest.max(world.body_position(&hero).unwrap().y);
        }

        assert!(highest > 2.0, "jumped to {highest}");
        assert_eq!(world.characters(), vec![hero]);
        assert!(!world.set_character_input(&id(), Vec3::X, None));
        assert_eq!(world.character_grounded(&id()), None);
    }

    #[test]
    fn a_character_stops_a_rolling_ball_and_stands_on_a_box() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let hero = walker(&mut world, Vec3::new(0.0, 1.0, 0.0));
        let ball = add(&mut world, dynamic(), Vec3::new(-3.0, 0.5, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        world.set_velocity(&ball, Vec3::new(3.0, 0.0, 0.0));
        run(&mut world, 2.0);

        // The ball can't go through the character (the capsule is 0.5 wide, the ball 0.5 round).
        assert!(world.body_position(&ball).unwrap().x < -0.5, "{:?}", world.body_position(&ball));
        assert!(near(world.body_position(&hero).unwrap().x, 0.0, 0.05), "a ball does not push a character");

        // A box in the way is something to stand on: the character lands on top of it.
        let mut other = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut other, 0.5);
        add(&mut other, immovable(BodyKind::Static), Vec3::new(0.0, 0.5, 0.0), WorldCollider { size: Vec3::new(2.0, 1.0, 2.0), ..collider(ColliderShape::Box, Vec3::ZERO) });

        let climber = walker(&mut other, Vec3::new(0.0, 4.0, 0.0));

        run(&mut other, 2.0);
        assert!(near(other.body_position(&climber).unwrap().y, 2.0, 0.03), "{:?}", other.body_position(&climber));
    }

    #[test]
    fn a_character_in_a_scene_is_built_from_its_component_and_walks_when_told() {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");

        SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Floor, None).unwrap();

        let hero = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Character, None).unwrap();
        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());

        assert_eq!(world.characters(), vec![hero]);

        run(&mut world, 1.0);
        world.set_character_input(&hero, Vec3::new(0.0, 0.0, 2.0), None);
        run(&mut world, 1.0);

        let position = world.body_position(&hero).unwrap();

        // The preset starts at (0, 1, -3), standing on the floor (its top is y = 0), and walked 2 forward.
        assert!(near(position.y, 1.0, 0.03) && near(position.z, -1.0, 0.1), "{position:?}");
        assert_eq!(world.poses().len(), 1, "the floor is static");
    }

    // ----- 2D -----

    fn place_2d(scene: &mut crate::scene::SceneModel, object: &AssetUuid, position: crate::math::Vec3, rotation_z: f32) {
        let component = query::find_object(&crate::mivc::Model::data(scene).objects, object).unwrap().components[0].id;

        SceneController
            .update_component(scene, object, component, |data| {
                if let ComponentData::Transform(transform) = data {
                    transform.position = position;
                    transform.rotation = crate::math::Vec3::new(0.0, 0.0, rotation_z);
                }
            })
            .unwrap();
    }

    fn scene_2d() -> (crate::scene::SceneModel, IdRegistryModel, AssetUuid) {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let ground = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Floor2D, None).unwrap();

        (scene, ids, ground)
    }

    fn z_angle(rotation: Quat) -> f32 {
        rotation.to_euler(EulerRot::YXZ).2.to_degrees()
    }

    #[test]
    fn a_2d_box_and_circle_land_on_a_2d_floor_and_rest_on_it() {
        let (mut scene, mut ids, _ground) = scene_2d();
        let square = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Physics2DBox, None).unwrap();
        let ball = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Physics2DCircle, None).unwrap();

        place_2d(&mut scene, &ball, crate::math::Vec3::new(3.0, 4.5, 0.0), 0.0);

        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());

        run(&mut world, 3.0);

        // The floor is 0.4 thick and centered at y = -2, so its top is at -1.8. A box rests half its height above it,
        // a circle its radius above it (both 0.5).
        for object in [square, ball] {
            let position = world.body_position(&object).unwrap();

            assert!(near(position.y, -1.3, 0.03), "{position:?}");
            assert_eq!(position.z, 0.0);
        }

        assert!(z_angle(world.rotation(&square).unwrap()).abs() < 1.0, "a box that falls flat stays flat");
        assert_eq!(world.poses().len(), 2, "the floor is static");
    }

    #[test]
    fn the_z_of_a_2d_object_does_not_matter_for_what_it_hits_and_is_given_back() {
        let (mut scene, mut ids, _ground) = scene_2d();
        let ball = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Physics2DCircle, None).unwrap();

        // The floor is at z = 0 and the ball at z = 5, as if it were drawn in front of it.
        place_2d(&mut scene, &ball, crate::math::Vec3::new(0.0, 4.0, 5.0), 0.0);

        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());

        run(&mut world, 3.0);

        let position = world.body_position(&ball).unwrap();

        assert!(near(position.y, -1.3, 0.03), "it should land on the floor: {position:?}");
        assert_eq!(position.z, 5.0, "its own Z is given back");
        assert_eq!(world.poses()[0].1.z, 5.0);
    }

    #[test]
    fn a_tilted_2d_box_falls_over_and_lies_flat() {
        let (mut scene, mut ids, _ground) = scene_2d();
        let square = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Physics2DBox, None).unwrap();

        place_2d(&mut scene, &square, crate::math::Vec3::new(0.0, 2.0, 0.0), 30.0);

        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());

        run(&mut world, 4.0);

        let flat = ((z_angle(world.rotation(&square).unwrap()) % 90.0) + 90.0) % 90.0;

        assert!(flat < 2.0 || flat > 88.0, "still tilted by {flat}");
        assert!(near(world.body_position(&square).unwrap().y, -1.3, 0.05), "{:?}", world.body_position(&square));
    }

    #[test]
    fn a_2d_body_with_frozen_rotation_never_turns() {
        use crate::components::Body2DData;

        let (mut scene, mut ids, _ground) = scene_2d();
        let square = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Physics2DBox, None).unwrap();
        let body = query::find_object(&crate::mivc::Model::data(&scene).objects, &square).unwrap().components[3].id;

        place_2d(&mut scene, &square, crate::math::Vec3::new(0.0, 2.0, 0.0), 30.0);
        SceneController
            .update_component(&mut scene, &square, body, |data| {
                *data = ComponentData::Body2D(Body2DData { freeze_rotation: true, ..Default::default() });
            })
            .unwrap();

        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());

        run(&mut world, 3.0);

        assert!((z_angle(world.rotation(&square).unwrap()) - 30.0).abs() < 0.1);
    }

    #[test]
    fn a_2d_hinge_makes_a_pendulum_in_the_plane() {
        use crate::components::{Joint2DData, Joint2DKind};

        let (mut scene, mut ids, _ground) = scene_2d();
        let ball = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Physics2DCircle, None).unwrap();

        // The ball hangs 1 to the right of the point (0, 3) it is held at.
        place_2d(&mut scene, &ball, crate::math::Vec3::new(1.0, 3.0, 2.0), 0.0);

        let joint = Joint2DData {
            kind: Joint2DKind::Hinge,
            anchor: crate::math::Vec2::new(-1.0, 0.0),
            connected_anchor: crate::math::Vec2::new(0.0, 3.0),
            ..Default::default()
        };

        SceneController.add_component(&mut scene, &mut ids, &ball, ComponentData::Joint2D(joint)).unwrap();

        let mut world = PhysicsWorld::from_scene(crate::mivc::Model::data(&scene), PhysicsSettings::default());
        let mut lowest = f32::MAX;

        for _ in 0..120 {
            world.step(FRAME);

            let position = world.body_position(&ball).unwrap();

            lowest = lowest.min(position.y);
            assert!(near((position - Vec3::new(0.0, 3.0, 2.0)).length(), 1.0, 0.05), "the arm stretched: {position:?}");
            assert_eq!(position.z, 2.0);
        }

        assert!(lowest < 2.2, "it should swing down, lowest was {lowest}");
    }

    #[test]
    fn a_planar_body_in_a_3d_world_never_leaves_its_plane() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let params = BodyParams { plane: Some(4.0), ..dynamic() };
        let object = add(&mut world, params, Vec3::new(0.0, 5.0, 3.0), collider(ColliderShape::Sphere, Vec3::ZERO));

        world.set_velocity(&object, Vec3::new(1.0, 0.0, 3.0));
        world.set_angular_velocity(&object, Vec3::new(2.0, 2.0, 1.0));
        run(&mut world, 1.0);

        // The Z it was built with (3.0) is forgotten, it is reported at 4.0, and it only spins around Z.
        assert_eq!(world.body_position(&object).unwrap().z, 4.0);
        assert_eq!(world.velocity(&object).unwrap().z, 0.0);
        assert_eq!(world.angular_velocity(&object).unwrap().x, 0.0);
        assert_eq!(world.angular_velocity(&object).unwrap().y, 0.0);
        assert!(world.body_position(&object).unwrap().x > 0.5);
    }

    // ----- reports and teleporting -----

    #[test]
    fn a_step_report_lists_what_touches_and_what_is_inside_a_trigger() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());
        let ground = floor(&mut world, 0.5);
        let zone_shape = WorldCollider { size: Vec3::new(4.0, 2.0, 4.0), trigger: true, ..collider(ColliderShape::Box, Vec3::ZERO) };
        let zone = add(&mut world, immovable(BodyKind::Static), Vec3::new(0.0, 1.0, 0.0), zone_shape);
        let ball = add(&mut world, dynamic(), Vec3::new(0.0, 0.5, 0.0), collider(ColliderShape::Sphere, Vec3::ZERO));
        let mut last = StepReport::default();

        for _ in 0..30 {
            last = world.step_report(FRAME);
        }

        // The ball lies on the floor, inside the zone.
        assert!(last.touching.iter().any(|pair| [pair.0, pair.1].contains(&ground) && [pair.0, pair.1].contains(&ball)), "{last:?}");
        assert!(last.in_triggers.iter().any(|pair| [pair.0, pair.1].contains(&zone) && [pair.0, pair.1].contains(&ball)), "{last:?}");
    }

    #[test]
    fn a_teleported_body_is_where_it_was_sent_and_keeps_its_speed() {
        let mut world = PhysicsWorld::new(PhysicsSettings { gravity: Vec3::ZERO, ..Default::default() });
        let ball = add(&mut world, dynamic(), Vec3::ZERO, collider(ColliderShape::Sphere, Vec3::ZERO));

        world.set_velocity(&ball, Vec3::new(2.0, 0.0, 0.0));
        assert!(world.teleport(&ball, Vec3::new(10.0, 5.0, 0.0), None));
        run(&mut world, 1.0);

        assert!((world.body_position(&ball).unwrap() - Vec3::new(12.0, 5.0, 0.0)).length() < 0.05);
        assert!(!world.teleport(&id(), Vec3::ZERO, None));

        // Turned too, when asked.
        world.teleport(&ball, Vec3::ZERO, Some(Quat::from_rotation_y(1.0)));
        assert!(world.rotation(&ball).unwrap().angle_between(Quat::from_rotation_y(1.0)) < 1e-4);
    }

    #[test]
    fn a_teleported_character_stays_where_it_was_sent() {
        let mut world = PhysicsWorld::new(PhysicsSettings::default());

        floor(&mut world, 0.5);

        let hero = walker(&mut world, Vec3::new(0.0, 1.0, 0.0));

        run(&mut world, 0.5);
        world.teleport(&hero, Vec3::new(5.0, 1.0, 5.0), None);
        run(&mut world, 0.5);

        let position = world.body_position(&hero).unwrap();

        assert!(near(position.x, 5.0, 0.05) && near(position.z, 5.0, 0.05) && near(position.y, 1.0, 0.03), "{position:?}");
    }
}
