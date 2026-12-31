//! A character that walks: a capsule moved by game code with a wanted speed.
//!
//! Each step it:
//! 1. walks sideways, then is pushed out of whatever it ran into (so it slides along walls),
//! 2. if a low ledge stopped it, tries again from a step higher and lands on top (so it climbs stairs),
//! 3. falls with gravity or jumps, and is stopped by the ground and by ceilings,
//! 4. sticks to the ground when walking down slopes and steps,
//! 5. finds out if it stands on ground that is not too steep.
//!
//! It is not a physical body: nothing pushes it, and it does not push dynamic bodies (they just can't go through it).
//! On ground that is too steep it slowly slides down instead of standing.

use super::convex::Convex;
use super::gjk::penetration;
use super::world::WorldCollider;
use crate::components::ColliderShape;
use crate::identity::AssetUuid;
use glam::{Quat, Vec3};

/// A small gap kept between the capsule and what it touches, so it never ends up inside.
const SKIN: f32 = 0.005;

/// How far below the feet the ground still counts as "standing on it".
const GROUND_PROBE: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterSettings {
    /// The whole height of the capsule, round ends included.
    pub height: f32,
    pub radius: f32,
    /// Where the middle of the capsule is compared to the position of the character.
    pub center: Vec3,
    /// The highest ledge it walks up.
    pub step_height: f32,
    /// The steepest slope it can stand on, in radians.
    pub max_slope: f32,
}

impl Default for CharacterSettings {
    fn default() -> Self {
        Self { height: 2.0, radius: 0.5, center: Vec3::ZERO, step_height: 0.3, max_slope: 45.0_f32.to_radians() }
    }
}

/// What happened in one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepResult {
    /// How far the character moved.
    pub moved: Vec3,
    pub grounded: bool,
    /// It jumped into a ceiling.
    pub hit_ceiling: bool,
}

#[derive(Clone, Debug)]
pub struct CharacterController {
    settings: CharacterSettings,
    /// The capsule as a collider, for the collision test. Its position is filled in when it is used.
    template: WorldCollider,
    position: Vec3,
    velocity_y: f32,
    grounded: bool,
    ground_normal: Vec3,
    jump_request: Option<f32>,
}

impl CharacterController {
    /// `object` is the object the character belongs to: its own colliders are never in its way.
    pub fn new(object: AssetUuid, settings: CharacterSettings, position: Vec3) -> Self {
        let template = WorldCollider {
            object,
            shape: ColliderShape::Capsule,
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            size: Vec3::ZERO,
            radius: settings.radius.max(0.01),
            height: settings.height.max(settings.radius * 2.0),
            sides: 6,
            trigger: false,
            friction: 0.5,
            bounciness: 0.0,
        };

        Self { settings, template, position, velocity_y: 0.0, grounded: false, ground_normal: Vec3::Y, jump_request: None }
    }

    pub fn position(&self) -> Vec3 {
        self.position
    }

    /// Puts the character somewhere else (a teleport). It stops falling.
    pub fn set_position(&mut self, position: Vec3) {
        self.position = position;
        self.velocity_y = 0.0;
    }

    pub fn grounded(&self) -> bool {
        self.grounded
    }

    /// The direction the ground under the feet faces (up when not on the ground).
    pub fn ground_normal(&self) -> Vec3 {
        self.ground_normal
    }

    /// How fast it moves up (negative = falling).
    pub fn velocity_y(&self) -> f32 {
        self.velocity_y
    }

    /// The capsule as a collider, where the character is now.
    pub fn collider(&self) -> WorldCollider {
        WorldCollider { position: self.position + self.settings.center, ..self.template.clone() }
    }

    /// Asks for a jump with this upward speed in meters per second. It only happens if the character stands on the ground
    /// when the next step is made.
    pub fn jump(&mut self, speed: f32) {
        self.jump_request = Some(speed);
    }

    fn capsule_at(&self, position: Vec3) -> Convex {
        Convex::new(&self.template, position + self.settings.center)
    }

    /// The things the character can run into: solid colliders that are not its own.
    fn obstacles(&self, colliders: &[WorldCollider]) -> Vec<Convex> {
        colliders
            .iter()
            .filter(|collider| !collider.trigger && collider.object != self.template.object)
            .map(|collider| Convex::new(collider, collider.position).with_rotation(collider.rotation))
            .collect()
    }

    /// Pushes the capsule out of everything it overlaps. Each push direction (away from the obstacle) is added to `pushes`.
    fn push_out(&self, obstacles: &[Convex], mut position: Vec3, pushes: &mut Vec<Vec3>) -> Vec3 {
        for _ in 0..4 {
            let mut moved = false;

            for obstacle in obstacles {
                let capsule = self.capsule_at(position);

                if (capsule.center() - obstacle.center()).length() > capsule.bounding_radius() + obstacle.bounding_radius() {
                    continue;
                }

                if let Some(found) = penetration(&capsule, obstacle) {
                    let away = -found.normal;

                    position += away * (found.depth + SKIN);
                    pushes.push(away);
                    moved = true;
                }
            }

            if !moved {
                break;
            }
        }

        position
    }

    /// Moves by `delta` in small pieces (so it can't jump through a thin wall) and pushes out after each.
    /// Returns the new position and the push directions.
    fn slide(&self, obstacles: &[Convex], from: Vec3, delta: Vec3) -> (Vec3, Vec<Vec3>) {
        let pieces = (delta.length() / (self.template.radius * 0.5)).ceil().max(1.0) as usize;
        let piece = delta / pieces as f32;
        let mut position = from;
        let mut pushes = Vec::new();

        for _ in 0..pieces {
            position = self.push_out(obstacles, position + piece, &mut pushes);
        }

        (position, pushes)
    }

    fn touches(&self, obstacles: &[Convex], position: Vec3) -> bool {
        let capsule = self.capsule_at(position);

        obstacles.iter().any(|obstacle| {
            (capsule.center() - obstacle.center()).length() <= capsule.bounding_radius() + obstacle.bounding_radius()
                && penetration(&capsule, obstacle).is_some()
        })
    }

    /// The direction the ground just under `position` faces: the most upward one, or None if there is no ground.
    fn ground_below(&self, obstacles: &[Convex], position: Vec3) -> Option<Vec3> {
        let capsule = self.capsule_at(position - Vec3::Y * GROUND_PROBE);
        let mut best: Option<Vec3> = None;

        for obstacle in obstacles {
            if (capsule.center() - obstacle.center()).length() > capsule.bounding_radius() + obstacle.bounding_radius() {
                continue;
            }

            if let Some(found) = penetration(&capsule, obstacle) {
                let facing = -found.normal;

                if facing.y > 0.0 && best.map_or(true, |known| facing.y > known.y) {
                    best = Some(facing);
                }
            }
        }

        best
    }

    fn walkable(&self, obstacles: &[Convex], position: Vec3) -> bool {
        self.ground_below(obstacles, position).map_or(false, |normal| normal.y >= self.settings.max_slope.cos())
    }

    /// Lowers the capsule until it touches something, but not further than `max_distance`.
    /// Returns where it stopped, or None if there is nothing to land on that close.
    fn drop(&self, obstacles: &[Convex], from: Vec3, max_distance: f32) -> Option<Vec3> {
        if self.touches(obstacles, from) {
            return Some(from);
        }

        let step = 0.05;
        let mut distance = 0.0;

        loop {
            distance = (distance + step).min(max_distance);

            if self.touches(obstacles, from - Vec3::Y * distance) {
                break;
            }

            if distance >= max_distance {
                return None;
            }
        }

        // Somewhere between the last free height and the first height that touches.
        let (mut free, mut hit) = ((distance - step).max(0.0), distance);

        for _ in 0..6 {
            let middle = (free + hit) * 0.5;

            if self.touches(obstacles, from - Vec3::Y * middle) {
                hit = middle;
            } else {
                free = middle;
            }
        }

        Some(from - Vec3::Y * free)
    }

    /// Moves the character for `dt` seconds. `wish_velocity` is the wanted walking speed (only x and z are used),
    /// `gravity` is the acceleration up (negative, like -9.81). `colliders` is everything in the world.
    pub fn step(&mut self, colliders: &[WorldCollider], wish_velocity: Vec3, gravity: f32, dt: f32) -> StepResult {
        let obstacles = self.obstacles(colliders);
        let start = self.position;
        let was_grounded = self.grounded;

        // 1. Walking.
        let delta = Vec3::new(wish_velocity.x, 0.0, wish_velocity.z) * dt;

        if delta.length_squared() > 1e-12 {
            let (flat, _) = self.slide(&obstacles, start, delta);
            let covered = |position: Vec3| Vec3::new(position.x - start.x, 0.0, position.z - start.z).length();
            let mut result = flat;

            // 2. Stopped short on the ground: maybe a low ledge. Try again from a step higher and land on top.
            if was_grounded && self.settings.step_height > 0.0 && covered(flat) < delta.length() * 0.9 {
                let (lifted, _) = self.slide(&obstacles, start, Vec3::Y * self.settings.step_height);
                let (stepped, _) = self.slide(&obstacles, lifted, delta);

                if covered(stepped) > covered(flat) + 1e-3 {
                    if let Some(landed) = self.drop(&obstacles, stepped, self.settings.step_height + GROUND_PROBE) {
                        if self.walkable(&obstacles, landed) {
                            result = landed;
                        }
                    }
                }
            }

            self.position = result;
        }

        // 3. Jumping and falling. Standing on the ground it is only pressed down a little, so it does not build up speed.
        if let Some(speed) = self.jump_request.take() {
            if was_grounded {
                self.velocity_y = speed;
                self.grounded = false;
            }
        }

        let jumped = self.velocity_y > 0.0;

        if self.grounded && !jumped {
            self.velocity_y = gravity * dt;
        } else {
            self.velocity_y += gravity * dt;
        }

        let (after, pushes) = self.slide(&obstacles, self.position, Vec3::Y * self.velocity_y * dt);
        let mut hit_ceiling = false;

        self.position = after;

        if self.velocity_y > 0.0 && pushes.iter().any(|push| push.y < -0.5) {
            self.velocity_y = 0.0;
            hit_ceiling = true;
        }

        if self.velocity_y <= 0.0 && pushes.iter().any(|push| push.y > 0.0) {
            self.velocity_y = 0.0;
        }

        // 4. Walking down a slope or a step: follow the ground instead of flying off it.
        if was_grounded && !jumped {
            if let Some(down) = self.drop(&obstacles, self.position, self.settings.step_height + GROUND_PROBE) {
                if self.walkable(&obstacles, down) {
                    self.position = down;
                }
            }
        }

        // 5. Standing on something that is not too steep?
        match self.ground_below(&obstacles, self.position) {
            Some(normal) if normal.y >= self.settings.max_slope.cos() && self.velocity_y <= 0.0 => {
                self.grounded = true;
                self.ground_normal = normal;
            }
            _ => {
                self.grounded = false;
                self.ground_normal = Vec3::Y;
            }
        }

        StepResult { moved: self.position - start, grounded: self.grounded, hit_ceiling }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{IdController, IdRegistryModel};

    const FRAME: f32 = 1.0 / 60.0;
    const GRAVITY: f32 = -9.81;

    fn id() -> AssetUuid {
        IdController.new_uuid(&mut IdRegistryModel::default())
    }

    fn solid(position: Vec3, size: Vec3) -> WorldCollider {
        WorldCollider {
            object: id(),
            shape: ColliderShape::Box,
            position,
            rotation: Quat::IDENTITY,
            size,
            radius: 0.0,
            height: 0.0,
            sides: 6,
            trigger: false,
            friction: 0.5,
            bounciness: 0.0,
        }
    }

    /// A wide floor whose top is at y = 0.
    fn floor() -> WorldCollider {
        solid(Vec3::new(0.0, -0.5, 0.0), Vec3::new(40.0, 1.0, 40.0))
    }

    fn character(position: Vec3) -> CharacterController {
        CharacterController::new(id(), CharacterSettings::default(), position)
    }

    fn run(controller: &mut CharacterController, world: &[WorldCollider], wish: Vec3, seconds: f32) {
        for _ in 0..(seconds / FRAME).round() as usize {
            controller.step(world, wish, GRAVITY, FRAME);
        }
    }

    fn near(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn in_the_air_the_character_falls() {
        let mut controller = character(Vec3::new(0.0, 10.0, 0.0));

        run(&mut controller, &[], Vec3::ZERO, 1.0);

        assert!(near(controller.position().y, 10.0 - 4.905, 0.2), "{:?}", controller.position());
        assert!(!controller.grounded());
        assert!(controller.velocity_y() < -9.0);
    }

    #[test]
    fn it_lands_on_the_floor_and_stays_there_standing() {
        let mut controller = character(Vec3::new(0.0, 3.0, 0.0));

        run(&mut controller, &[floor()], Vec3::ZERO, 2.0);

        // The middle of a capsule of height 2 is 1 above the feet.
        assert!(near(controller.position().y, 1.0, 0.03), "{:?}", controller.position());
        assert!(controller.grounded());
        assert!(near(controller.ground_normal().y, 1.0, 1e-3));
        assert!(controller.velocity_y().abs() < 0.5);
    }

    #[test]
    fn it_walks_at_the_wanted_speed_and_stays_on_the_ground() {
        let mut controller = character(Vec3::new(0.0, 1.0, 0.0));
        let world = [floor()];

        run(&mut controller, &world, Vec3::ZERO, 0.5);
        run(&mut controller, &world, Vec3::new(3.0, 0.0, 0.0), 1.0);

        assert!(near(controller.position().x, 3.0, 0.1), "{:?}", controller.position());
        assert!(near(controller.position().y, 1.0, 0.03), "{:?}", controller.position());
        assert!(controller.grounded());
    }

    #[test]
    fn it_stops_at_a_wall_and_slides_along_it() {
        // A wall whose face is at x = 2.
        let world = [floor(), solid(Vec3::new(2.5, 2.0, 0.0), Vec3::new(1.0, 4.0, 20.0))];
        let mut straight = character(Vec3::new(0.0, 1.0, 0.0));
        let mut diagonal = character(Vec3::new(0.0, 1.0, 0.0));

        run(&mut straight, &world, Vec3::new(3.0, 0.0, 0.0), 2.0);
        run(&mut diagonal, &world, Vec3::new(3.0, 0.0, 3.0), 2.0);

        // The capsule has a radius of 0.5, so its middle stops 0.5 before the wall.
        assert!(near(straight.position().x, 1.5, 0.05), "{:?}", straight.position());
        assert!(near(straight.position().z, 0.0, 0.05));
        // Walking into the wall at an angle, it slides along it at the full speed of the sideways part: 3 * 2 = 6.
        assert!(near(diagonal.position().x, 1.5, 0.05), "{:?}", diagonal.position());
        assert!(near(diagonal.position().z, 6.0, 0.4), "{:?}", diagonal.position());
    }

    #[test]
    fn a_low_ledge_is_climbed_and_a_high_one_is_not() {
        for (ledge, climbs) in [(0.2, true), (0.6, false)] {
            // A block whose face is at x = 2 and whose top is `ledge` high.
            let world = [floor(), solid(Vec3::new(4.0, ledge * 0.5, 0.0), Vec3::new(4.0, ledge, 20.0))];
            let mut controller = character(Vec3::new(0.0, 1.0, 0.0));

            run(&mut controller, &world, Vec3::ZERO, 0.3);
            run(&mut controller, &world, Vec3::new(3.0, 0.0, 0.0), 2.0);

            if climbs {
                assert!(controller.position().x > 3.0, "stuck at {:?}", controller.position());
                assert!(near(controller.position().y, 1.0 + ledge, 0.03), "{:?}", controller.position());
                assert!(controller.grounded());
            } else {
                assert!(near(controller.position().x, 1.5, 0.1), "climbed a ledge that is too high: {:?}", controller.position());
                assert!(near(controller.position().y, 1.0, 0.03));
            }
        }
    }

    #[test]
    fn walking_off_a_small_step_follows_the_ground_down() {
        let world = [floor(), solid(Vec3::new(-2.0, 0.1, 0.0), Vec3::new(4.0, 0.2, 20.0))];
        let mut controller = character(Vec3::new(-3.0, 1.2, 0.0));

        run(&mut controller, &world, Vec3::ZERO, 0.5);
        assert!(near(controller.position().y, 1.2, 0.03));

        run(&mut controller, &world, Vec3::new(3.0, 0.0, 0.0), 1.0);

        assert!(controller.position().x > 0.0, "{:?}", controller.position());
        assert!(near(controller.position().y, 1.0, 0.03), "floated at {:?}", controller.position());
        assert!(controller.grounded());
    }

    #[test]
    fn a_jump_rises_by_its_speed_and_lands_again_and_a_jump_in_the_air_is_ignored() {
        let mut controller = character(Vec3::new(0.0, 1.0, 0.0));
        let world = [floor()];

        run(&mut controller, &world, Vec3::ZERO, 0.5);
        assert!(controller.grounded());

        controller.jump(5.0);

        let mut highest = 0.0_f32;

        for frame in 0..90 {
            controller.step(&world, Vec3::ZERO, GRAVITY, FRAME);
            highest = highest.max(controller.position().y);

            // Pressing jump again in the air does nothing.
            if frame == 20 {
                assert!(!controller.grounded());
                controller.jump(50.0);
            }
        }

        // The top of a jump with 5 m/s is 5^2 / (2 * 9.81) = 1.27 above the start.
        assert!(near(highest, 1.0 + 1.27, 0.15), "jumped to {highest}");
        assert!(controller.grounded(), "it should be back on the ground");
        assert!(near(controller.position().y, 1.0, 0.03));
    }

    #[test]
    fn a_ceiling_stops_a_jump() {
        // The ceiling's underside is at y = 2.5, the head is at 2.0 when standing, so there is 0.5 of room.
        let world = [floor(), solid(Vec3::new(0.0, 3.0, 0.0), Vec3::new(20.0, 1.0, 20.0))];
        let mut controller = character(Vec3::new(0.0, 1.0, 0.0));
        let mut bumped = false;
        let mut highest = 0.0_f32;

        run(&mut controller, &world, Vec3::ZERO, 0.5);
        controller.jump(5.0);

        for _ in 0..60 {
            bumped |= controller.step(&world, Vec3::ZERO, GRAVITY, FRAME).hit_ceiling;
            highest = highest.max(controller.position().y);
        }

        assert!(bumped, "it should have hit the ceiling");
        assert!(highest < 1.0 + 0.5 + 0.05, "went through the ceiling: {highest}");
    }

    #[test]
    fn a_gentle_slope_can_be_stood_on_and_climbed_and_a_steep_one_cannot() {
        let ramp = |degrees: f32| WorldCollider { rotation: Quat::from_rotation_z(degrees.to_radians()), ..solid(Vec3::ZERO, Vec3::new(10.0, 0.4, 6.0)) };

        let gentle = [ramp(20.0)];
        let mut walker = character(Vec3::new(-1.0, 4.0, 0.0));

        run(&mut walker, &gentle, Vec3::ZERO, 2.0);
        assert!(walker.grounded(), "should stand on a 20 degree slope");
        assert!(near(walker.ground_normal().y, 20.0_f32.to_radians().cos(), 0.02), "{:?}", walker.ground_normal());

        let before = walker.position().y;

        run(&mut walker, &gentle, Vec3::new(2.0, 0.0, 0.0), 1.0);
        assert!(walker.position().y > before + 0.4, "should walk up the slope: {before} to {:?}", walker.position());

        let steep = [ramp(60.0)];
        let mut slider = character(Vec3::new(-0.5, 4.0, 0.0));

        run(&mut slider, &steep, Vec3::ZERO, 2.0);
        assert!(!slider.grounded(), "can't stand on a 60 degree slope");
    }

    #[test]
    fn triggers_and_its_own_collider_are_not_in_the_way() {
        let mut controller = character(Vec3::new(0.0, 3.0, 0.0));
        let mut area = solid(Vec3::new(0.0, 1.0, 0.0), Vec3::new(4.0, 2.0, 4.0));
        let mut own = solid(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 2.0, 1.0));

        area.trigger = true;
        own.object = controller.template.object;

        run(&mut controller, &[floor(), area, own], Vec3::ZERO, 2.0);

        assert!(near(controller.position().y, 1.0, 0.03), "{:?}", controller.position());
    }

    #[test]
    fn the_capsule_collider_follows_the_character() {
        let settings = CharacterSettings { center: Vec3::new(0.0, 0.2, 0.0), ..Default::default() };
        let controller = CharacterController::new(id(), settings, Vec3::new(1.0, 2.0, 3.0));
        let collider = controller.collider();

        assert_eq!(collider.shape, ColliderShape::Capsule);
        assert_eq!(collider.position, Vec3::new(1.0, 2.2, 3.0));
        assert_eq!((collider.radius, collider.height), (0.5, 2.0));
    }
}
