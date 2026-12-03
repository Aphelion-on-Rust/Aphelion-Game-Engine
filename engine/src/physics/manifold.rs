//! Where two overlapping shapes touch.
//!
//! GJK and EPA (`gjk.rs`) give ONE direction and depth. A box lying on the floor touches along its whole
//! bottom, and if only one point were used it would tip over on that point. So several contact points are
//! found: the shapes are asked for their points farthest in directions that lean a little away from the push
//! direction. For a box face, the four leaning directions find its four corners.

use super::convex::Convex;
use glam::Vec3;

/// A point where the shapes touch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// Halfway between the two surfaces, in the world.
    pub point: Vec3,
    /// How deep the shapes overlap at this point, along the push direction.
    pub depth: f32,
}

/// Two directions at a right angle to `normal` and to each other.
fn tangents(normal: Vec3) -> (Vec3, Vec3) {
    let helper = if normal.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
    let first = normal.cross(helper).normalize();

    (first, normal.cross(first))
}

/// The contact points of two overlapping shapes. `normal` points from `a` to `b` and `depth` is how far they
/// overlap (both from `penetration`). At most 8 points, and at least 1.
pub fn contacts(a: &Convex, b: &Convex, normal: Vec3, depth: f32) -> Vec<Contact> {
    let (first, second) = tangents(normal);
    let mut directions = vec![normal];

    // Lean away from the push direction toward the four diagonals.
    for (x, y) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        directions.push((normal + (first * x + second * y) * 0.2).normalize());
    }

    // How far each shape reaches along the push direction: a is the part of `a` deepest in `b` and the other way.
    let a_reach = a.support(normal).dot(normal);
    let b_reach = b.support(-normal).dot(normal);
    let slack = 0.005;
    let mut found: Vec<Contact> = Vec::new();
    let mut add = |point: Vec3, depth: f32| {
        // A point must be near the other shape, or it is just a far corner of a big flat shape.
        if depth > -slack && found.len() < 8 && !found.iter().any(|known| (known.point - point).length() < 0.02) {
            found.push(Contact { point, depth });
        }
    };

    for direction in directions {
        let from_a = a.support(direction);
        let from_a_depth = from_a.dot(normal) - b_reach;

        if (from_a - b.center()).length() <= b.bounding_radius() + 0.05 {
            add(from_a - normal * from_a_depth * 0.5, from_a_depth);
        }

        let from_b = b.support(-direction);
        let from_b_depth = a_reach - from_b.dot(normal);

        if (from_b - a.center()).length() <= a.bounding_radius() + 0.05 {
            add(from_b + normal * from_b_depth * 0.5, from_b_depth);
        }
    }

    if found.is_empty() {
        // Nothing found (very odd shapes): one contact halfway between the two deepest points.
        let middle = (a.support(normal) + b.support(-normal)) * 0.5;

        found.push(Contact { point: middle, depth });
    }

    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ColliderShape;
    use crate::identity::{IdController, IdRegistryModel};
    use crate::physics::gjk::penetration;
    use crate::physics::WorldCollider;
    use glam::Quat;

    fn collider(shape: ColliderShape) -> WorldCollider {
        WorldCollider {
            object: IdController.new_uuid(&mut IdRegistryModel::default()),
            shape,
            position: Vec3::ZERO,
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

    /// A very wide floor whose top is at y = 0.
    fn floor() -> Convex {
        Convex::new(&WorldCollider { size: Vec3::new(20.0, 1.0, 20.0), ..collider(ColliderShape::Box) }, Vec3::new(0.0, -0.5, 0.0))
    }

    fn contacts_of(a: &Convex, b: &Convex) -> Vec<Contact> {
        let found = penetration(a, b).expect("the shapes should overlap");

        contacts(a, b, found.normal, found.depth)
    }

    #[test]
    fn a_box_lying_on_the_floor_touches_at_its_four_corners() {
        let sunk = Convex::new(&collider(ColliderShape::Box), Vec3::new(0.0, 0.45, 0.0));
        let found = contacts_of(&sunk, &floor());

        assert_eq!(found.len(), 4, "{found:?}");

        for contact in &found {
            assert!((contact.point.x.abs() - 0.5).abs() < 0.01 && (contact.point.z.abs() - 0.5).abs() < 0.01, "{contact:?}");
            assert!((contact.point.y + 0.025).abs() < 0.01, "halfway between -0.05 and 0: {contact:?}");
            assert!((contact.depth - 0.05).abs() < 0.01);
        }
    }

    #[test]
    fn it_does_not_matter_which_shape_is_first() {
        let sunk = Convex::new(&collider(ColliderShape::Box), Vec3::new(0.0, 0.45, 0.0));
        let found = contacts_of(&floor(), &sunk);

        assert_eq!(found.len(), 4, "{found:?}");
        assert!(found.iter().all(|contact| contact.point.x.abs() < 0.51 && contact.point.z.abs() < 0.51));
    }

    #[test]
    fn a_box_standing_on_its_edge_touches_along_that_edge_only() {
        // Turned 45 degrees around Z, the lowest part is an edge along Z at 0.7071 below the middle.
        let mut turned = collider(ColliderShape::Box);

        turned.rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_4);

        let edge = Convex::new(&turned, Vec3::new(0.0, 0.5_f32.sqrt() - 0.05, 0.0));
        let found = contacts_of(&edge, &floor());

        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|contact| contact.point.x.abs() < 0.01));
        assert!(found[0].point.z * found[1].point.z < 0.0, "one at each end of the edge");
    }

    #[test]
    fn a_ball_on_the_floor_touches_at_one_point_under_its_middle() {
        let ball = Convex::new(&collider(ColliderShape::Sphere), Vec3::new(0.2, 0.48, -0.1));
        let found = contacts_of(&ball, &floor());

        assert!(!found.is_empty());
        assert!((found[0].point.x - 0.2).abs() < 0.02 && (found[0].point.z + 0.1).abs() < 0.02, "{found:?}");
    }

    #[test]
    fn every_pair_of_shapes_gives_between_one_and_eight_points_on_the_overlap() {
        let shapes = [ColliderShape::Box, ColliderShape::Sphere, ColliderShape::Capsule, ColliderShape::Cylinder, ColliderShape::Prism];

        for first in shapes {
            for second in shapes {
                let a = Convex::new(&collider(first), Vec3::ZERO);
                let b = Convex::new(&collider(second), Vec3::new(0.3, 0.2, 0.1));
                let found = contacts_of(&a, &b);

                assert!(!found.is_empty() && found.len() <= 8, "{first:?} and {second:?}: {}", found.len());

                for contact in found {
                    assert!(contact.point.is_finite(), "{first:?} and {second:?}");
                    assert!(contact.point.length() < 3.0, "{first:?} and {second:?}: {contact:?}");
                }
            }
        }
    }
}
