//! Physics. 8a: where the colliders are in the world, and what a ray hits. 8b: bodies that move and collide.
//!
//! - world.rs    every collider of a scene with its world position, rotation and scaled size
//! - raycast.rs  shooting a ray at the colliders
//! - character.rs a character that walks: slides along walls, climbs steps, follows slopes, jumps
//! - convex.rs   a collider as a solid that can say which of its points is farthest in a direction
//! - gjk.rs      do two solids overlap, how deep, and which way to push them apart
//! - manifold.rs where two overlapping solids touch (several contact points)
//! - sim.rs      the physics world: gravity, collisions, friction, bounce, joints, triggers and events

pub mod character;
pub mod convex;
pub mod gjk;
pub mod manifold;
pub mod raycast;
pub mod sim;
pub mod world;

pub use character::{CharacterController, CharacterSettings, StepResult};
pub use raycast::{raycast, RayHit};
pub use sim::{BodyParams, JointParams, PhysicsEvent, PhysicsEventKind, PhysicsSettings, PhysicsWorld, StepReport};
pub use world::{extract_colliders, extract_colliders_2d, WorldCollider, PLANE_DEPTH};
