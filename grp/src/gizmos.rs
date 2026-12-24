//! Outlines of things that are not drawn but should be seen in the editor, as lines.
//! Colliders: a box, a ball (three circles), a cylinder, a capsule and a prism. Joints: a small cross where the
//! joint holds, a line to where it holds on to the other object, and the axis of a hinge or slider.

use crate::frame::RenderLine;
use flux_engine::components::{Collider2DShape, ColliderShape, JointKind};
use flux_engine::identity::AssetUuid;
use flux_engine::physics::WorldCollider;
use flux_engine::scene::transform::world_matrix;
use flux_engine::scene::{ComponentData, SceneData};
use glam::Vec3;
use std::f32::consts::PI;

/// Round shapes are drawn with this many straight pieces per circle.
const SEGMENTS: usize = 24;

/// Collects the lines of one collider. Points are given in the collider's own space (the middle is the
/// origin) and turned into the world when a line is added.
struct Outline<'a> {
    collider: &'a WorldCollider,
    color: [f32; 4],
    lines: Vec<RenderLine>,
}

impl Outline<'_> {
    fn world(&self, local: Vec3) -> Vec3 {
        self.collider.rotation * local + self.collider.position
    }

    fn segment(&mut self, from: Vec3, to: Vec3) {
        let line = RenderLine { from: self.world(from), to: self.world(to), color: self.color };

        self.lines.push(line);
    }

    /// Points on a circle (or part of one) in the plane spanned by `u` and `v`. `count + 1` points.
    fn arc(&mut self, center: Vec3, radius: f32, (u, v): (Vec3, Vec3), from: f32, to: f32, count: usize) {
        let point = |step: usize| {
            let angle = from + (to - from) * step as f32 / count as f32;

            center + (u * angle.cos() + v * angle.sin()) * radius
        };

        for step in 0..count {
            self.segment(point(step), point(step + 1));
        }
    }

    fn circle(&mut self, center: Vec3, radius: f32, plane: (Vec3, Vec3)) {
        self.arc(center, radius, plane, 0.0, 2.0 * PI, SEGMENTS);
    }
}

/// The lines that show a collider.
pub fn collider_lines(collider: &WorldCollider, color: [f32; 4]) -> Vec<RenderLine> {
    let mut outline = Outline { collider, color, lines: Vec::new() };
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);

    match collider.shape {
        ColliderShape::Box => {
            let half = collider.size * 0.5;
            let corner = |index: usize| {
                Vec3::new(
                    if index & 1 == 0 { -half.x } else { half.x },
                    if index & 2 == 0 { -half.y } else { half.y },
                    if index & 4 == 0 { -half.z } else { half.z },
                )
            };

            // Every pair of corners that differ in exactly one axis is an edge: 12 of them.
            for index in 0..8 {
                for axis in 0..3 {
                    let other = index ^ (1 << axis);

                    if index < other {
                        outline.segment(corner(index), corner(other));
                    }
                }
            }
        }
        ColliderShape::Sphere => {
            outline.circle(Vec3::ZERO, collider.radius, (x, y));
            outline.circle(Vec3::ZERO, collider.radius, (x, z));
            outline.circle(Vec3::ZERO, collider.radius, (y, z));
        }
        ColliderShape::Cylinder | ColliderShape::Capsule => {
            let half = collider.half_straight();
            let radius = collider.radius;
            let (top, bottom) = (Vec3::new(0.0, half, 0.0), Vec3::new(0.0, -half, 0.0));

            outline.circle(top, radius, (x, z));
            outline.circle(bottom, radius, (x, z));

            for side in [x, -x, z, -z] {
                outline.segment(top + side * radius, bottom + side * radius);
            }

            if collider.shape == ColliderShape::Capsule {
                // A half circle on each end, seen from the front and from the side.
                for plane in [(x, y), (z, y)] {
                    outline.arc(top, radius, plane, 0.0, PI, SEGMENTS / 2);
                    outline.arc(bottom, radius, plane, PI, 2.0 * PI, SEGMENTS / 2);
                }
            }
        }
        ColliderShape::Prism => {
            let half = collider.height * 0.5;
            let sides = collider.sides.max(3) as usize;
            let corner = |index: usize, height: f32| {
                let angle = 2.0 * PI * (index % sides) as f32 / sides as f32;

                Vec3::new(collider.radius * angle.cos(), height, collider.radius * angle.sin())
            };

            for index in 0..sides {
                outline.segment(corner(index, half), corner(index + 1, half));
                outline.segment(corner(index, -half), corner(index + 1, -half));
                outline.segment(corner(index, half), corner(index, -half));
            }
        }
    }

    outline.lines
}

/// The outline of the 2D colliders of the selected objects, flat in the XY plane at the object's own Z:
/// green, or cyan for a trigger. A box is a rectangle, a circle is a circle, a capsule is a stadium.
pub fn collider2d_lines(scene: &SceneData, selected: &[AssetUuid]) -> Vec<RenderLine> {
    let mut lines = Vec::new();

    for object in scene.objects.iter().filter(|object| selected.contains(&object.uuid)) {
        let Some(matrix) = world_matrix(&scene.objects, &object.uuid) else {
            continue;
        };
        let (scale, rotation, _) = matrix.to_scale_rotation_translation();
        let scale = scale.abs();

        if scale.x <= 1e-6 || scale.y <= 1e-6 {
            continue;
        }

        let turn = glam::Quat::from_rotation_z(rotation.to_euler(glam::EulerRot::YXZ).2);

        for entry in &object.components {
            let ComponentData::Collider2D(collider) = &entry.data else {
                continue;
            };

            let middle = matrix.transform_point3(Vec3::new(collider.offset.x, collider.offset.y, 0.0));
            let color = if collider.trigger { [0.2, 0.85, 1.0, 1.0] } else { [0.3, 1.0, 0.4, 1.0] };
            let mut segment = |from: Vec3, to: Vec3| lines.push(RenderLine { from: middle + turn * from, to: middle + turn * to, color });
            // Points on a circle (or part of one) around `center`, as `count` pieces.
            let mut arc = |center: Vec3, radius: f32, from: f32, to: f32, count: usize, segment: &mut dyn FnMut(Vec3, Vec3)| {
                let point = |step: usize| {
                    let angle = from + (to - from) * step as f32 / count as f32;

                    center + Vec3::new(angle.cos(), angle.sin(), 0.0) * radius
                };

                for step in 0..count {
                    segment(point(step), point(step + 1));
                }
            };

            match collider.shape {
                Collider2DShape::Box => {
                    let (x, y) = (collider.size.x * scale.x * 0.5, collider.size.y * scale.y * 0.5);
                    let corners = [Vec3::new(-x, -y, 0.0), Vec3::new(x, -y, 0.0), Vec3::new(x, y, 0.0), Vec3::new(-x, y, 0.0)];

                    for index in 0..4 {
                        segment(corners[index], corners[(index + 1) % 4]);
                    }
                }
                Collider2DShape::Circle => {
                    arc(Vec3::ZERO, collider.radius * scale.x.max(scale.y), 0.0, 2.0 * PI, SEGMENTS, &mut segment);
                }
                Collider2DShape::Capsule => {
                    let radius = collider.radius * scale.x;
                    let half = (collider.height * scale.y * 0.5 - radius).max(0.0);

                    segment(Vec3::new(radius, -half, 0.0), Vec3::new(radius, half, 0.0));
                    segment(Vec3::new(-radius, -half, 0.0), Vec3::new(-radius, half, 0.0));
                    arc(Vec3::new(0.0, half, 0.0), radius, 0.0, PI, SEGMENTS / 2, &mut segment);
                    arc(Vec3::new(0.0, -half, 0.0), radius, PI, 2.0 * PI, SEGMENTS / 2, &mut segment);
                }
            }
        }
    }

    lines
}

/// The outline of the capsule of each selected object that has a CharacterBody (light blue).
pub fn character_lines(scene: &SceneData, selected: &[AssetUuid]) -> Vec<RenderLine> {
    let mut lines = Vec::new();

    for object in scene.objects.iter().filter(|object| selected.contains(&object.uuid)) {
        let Some(matrix) = world_matrix(&scene.objects, &object.uuid) else {
            continue;
        };

        for entry in &object.components {
            let ComponentData::CharacterBody(character) = &entry.data else {
                continue;
            };

            let capsule = WorldCollider {
                object: object.uuid,
                shape: ColliderShape::Capsule,
                position: matrix.transform_point3(Vec3::new(character.center.x, character.center.y, character.center.z)),
                // The capsule always stands up straight, whatever the object does.
                rotation: glam::Quat::IDENTITY,
                size: Vec3::ZERO,
                radius: character.radius,
                height: character.height.max(character.radius * 2.0),
                sides: 6,
                trigger: false,
                friction: 0.0,
                bounciness: 0.0,
            };

            lines.extend(collider_lines(&capsule, [0.4, 0.8, 1.0, 1.0]));
        }
    }

    lines
}

/// The lines that show the joints of the selected objects: a cross at the anchor (yellow), a line to the anchor on the
/// other side (yellow), and the axis of a hinge or slider (orange).
pub fn joint_lines(scene: &SceneData, selected: &[AssetUuid]) -> Vec<RenderLine> {
    let mut lines = Vec::new();
    let yellow = [1.0, 0.9, 0.2, 1.0];
    let orange = [1.0, 0.55, 0.1, 1.0];
    let vector = |v: &flux_engine::math::Vec3| Vec3::new(v.x, v.y, v.z);
    let mut add = |from: Vec3, to: Vec3, color: [f32; 4]| lines.push(RenderLine { from, to, color });

    for object in scene.objects.iter().filter(|object| selected.contains(&object.uuid)) {
        let Some(matrix) = world_matrix(&scene.objects, &object.uuid) else {
            continue;
        };

        for entry in &object.components {
            let ComponentData::Joint3D(joint) = &entry.data else {
                continue;
            };

            let anchor = matrix.transform_point3(vector(&joint.anchor));
            let other = match joint.connected {
                Some(connected) => world_matrix(&scene.objects, &connected)
                    .map_or(vector(&joint.connected_anchor), |other| other.transform_point3(vector(&joint.connected_anchor))),
                None => vector(&joint.connected_anchor),
            };

            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                add(anchor - axis * 0.1, anchor + axis * 0.1, yellow);
            }

            add(anchor, other, yellow);

            if matches!(joint.kind, JointKind::Hinge | JointKind::Slider) {
                let direction = matrix.transform_vector3(vector(&joint.axis)).normalize_or_zero();

                add(anchor - direction * 0.4, anchor + direction * 0.4, orange);
            }
        }
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use flux_engine::identity::{IdController, IdRegistryModel};
    use glam::Quat;

    fn collider(shape: ColliderShape) -> WorldCollider {
        WorldCollider {
            object: IdController.new_uuid(&mut IdRegistryModel::default()),
            shape,
            position: Vec3::new(1.0, 2.0, 3.0),
            rotation: Quat::IDENTITY,
            size: Vec3::new(2.0, 4.0, 6.0),
            radius: 0.5,
            height: 3.0,
            sides: 6,
            trigger: false,
            friction: 0.5,
            bounciness: 0.0,
        }
    }

    fn lines(shape: ColliderShape) -> Vec<RenderLine> {
        collider_lines(&collider(shape), [0.0, 1.0, 0.0, 1.0])
    }

    #[test]
    fn each_shape_has_the_expected_number_of_lines() {
        assert_eq!(lines(ColliderShape::Box).len(), 12);
        assert_eq!(lines(ColliderShape::Sphere).len(), 3 * SEGMENTS);
        assert_eq!(lines(ColliderShape::Cylinder).len(), 2 * SEGMENTS + 4);
        assert_eq!(lines(ColliderShape::Capsule).len(), 2 * SEGMENTS + 4 + 4 * (SEGMENTS / 2));
        assert_eq!(lines(ColliderShape::Prism).len(), 18);
    }

    #[test]
    fn a_box_is_outlined_at_its_size_and_position() {
        let lines = lines(ColliderShape::Box);
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));

        for line in &lines {
            for point in [line.from, line.to] {
                low = low.min(point);
                high = high.max(point);
            }
        }

        assert!((low - Vec3::new(0.0, 0.0, 0.0)).length() < 1e-5); // 1,2,3 minus half of 2,4,6
        assert!((high - Vec3::new(2.0, 4.0, 6.0)).length() < 1e-5);
    }

    #[test]
    fn round_shapes_stay_on_their_surface() {
        // Every point of a sphere outline is `radius` from the middle.
        for line in lines(ColliderShape::Sphere) {
            assert!(((line.from - Vec3::new(1.0, 2.0, 3.0)).length() - 0.5).abs() < 1e-4);
        }

        // A capsule of height 3 and radius 0.5 reaches 1.5 above and below its middle.
        let capsule = lines(ColliderShape::Capsule);
        let top = capsule.iter().flat_map(|line| [line.from.y, line.to.y]).fold(f32::MIN, f32::max);
        let bottom = capsule.iter().flat_map(|line| [line.from.y, line.to.y]).fold(f32::MAX, f32::min);

        assert!((top - 3.5).abs() < 1e-4 && (bottom - 0.5).abs() < 1e-4);
    }

    #[test]
    fn the_outline_turns_with_the_collider_and_keeps_its_color() {
        let mut turned = collider(ColliderShape::Box);

        turned.rotation = Quat::from_rotation_z(PI / 2.0);
        turned.position = Vec3::ZERO;

        let lines = collider_lines(&turned, [1.0, 0.0, 0.0, 1.0]);
        let tallest = lines.iter().flat_map(|line| [line.from.y, line.to.y]).fold(f32::MIN, f32::max);

        // The box is 2 wide, 4 tall, 6 deep. Turned a quarter around Z, the 2 side becomes the height: 1 above the middle.
        assert!((tallest - 1.0).abs() < 1e-4);
        assert!(lines.iter().all(|line| line.color == [1.0, 0.0, 0.0, 1.0]));
    }

    // ----- joints -----

    fn scene_with_joint(kind: JointKind, connected_anchor: flux_engine::math::Vec3) -> (flux_engine::scene::SceneModel, AssetUuid) {
        use flux_engine::components::Joint3DData;
        use flux_engine::scene::SceneController;

        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let object = SceneController.create_object(&mut scene, &mut ids, "Door", None).unwrap();
        let joint = Joint3DData { kind, connected_anchor, ..Default::default() };

        SceneController.add_component(&mut scene, &mut ids, &object, ComponentData::Joint3D(joint)).unwrap();
        (scene, object)
    }

    #[test]
    fn a_joint_is_drawn_as_a_cross_a_line_and_for_hinges_and_sliders_an_axis() {
        use flux_engine::mivc::Model;

        let anchor = flux_engine::math::Vec3::new(2.0, 3.0, 4.0);

        for (kind, count) in [(JointKind::Ball, 4), (JointKind::Fixed, 4), (JointKind::Spring, 4), (JointKind::Hinge, 5), (JointKind::Slider, 5)] {
            let (scene, object) = scene_with_joint(kind, anchor);
            let lines = joint_lines(scene.data(), &[object]);

            assert_eq!(lines.len(), count, "{kind:?}");
            // The line to the other side ends at the world point, because there is no connected object.
            assert!(lines.iter().any(|line| line.to == Vec3::new(2.0, 3.0, 4.0)), "{kind:?}");
        }
    }

    #[test]
    fn only_the_joints_of_the_selected_objects_are_drawn() {
        use flux_engine::mivc::Model;

        let (scene, object) = scene_with_joint(JointKind::Ball, flux_engine::math::Vec3::ZERO);

        assert!(joint_lines(scene.data(), &[]).is_empty());
        assert!(joint_lines(scene.data(), &[IdController.new_uuid(&mut IdRegistryModel::default())]).is_empty());
        assert!(!joint_lines(scene.data(), &[object]).is_empty());
    }

    // ----- characters -----

    #[test]
    fn a_selected_character_is_outlined_as_an_upright_capsule() {
        use flux_engine::components::CharacterBodyData;
        use flux_engine::mivc::Model;
        use flux_engine::scene::SceneController;

        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let object = SceneController.create_object(&mut scene, &mut ids, "Hero", None).unwrap();

        SceneController.add_component(&mut scene, &mut ids, &object, ComponentData::CharacterBody(CharacterBodyData::default())).unwrap();

        let lines = character_lines(scene.data(), &[object]);

        assert_eq!(lines.len(), 2 * SEGMENTS + 4 + 4 * (SEGMENTS / 2));
        assert!(character_lines(scene.data(), &[]).is_empty());

        // Height 2 and radius 0.5 around the middle of the object: reaches 1 above and below.
        let top = lines.iter().flat_map(|line| [line.from.y, line.to.y]).fold(f32::MIN, f32::max);

        assert!((top - 1.0).abs() < 1e-4);
    }

    // ----- 2D colliders -----

    fn scene_with_2d_collider(shape: Collider2DShape, z: f32) -> (flux_engine::scene::SceneModel, AssetUuid) {
        use flux_engine::components::Collider2DData;
        use flux_engine::mivc::Model;
        use flux_engine::scene::SceneController;

        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let object = SceneController.create_object(&mut scene, &mut ids, "Flat", None).unwrap();
        let transform = flux_engine::scene::query::find_object(&scene.data().objects, &object).unwrap().components[0].id;

        SceneController
            .update_component(&mut scene, &object, transform, |data| {
                if let ComponentData::Transform(transform) = data {
                    transform.position = flux_engine::math::Vec3::new(1.0, 2.0, z);
                }
            })
            .unwrap();
        SceneController
            .add_component(&mut scene, &mut ids, &object, ComponentData::Collider2D(Collider2DData { shape, ..Default::default() }))
            .unwrap();

        (scene, object)
    }

    #[test]
    fn each_2d_shape_has_the_expected_number_of_lines_and_stays_flat_at_the_z_of_its_object() {
        use flux_engine::mivc::Model;

        for (shape, count) in [(Collider2DShape::Box, 4), (Collider2DShape::Circle, SEGMENTS), (Collider2DShape::Capsule, 2 + SEGMENTS)] {
            let (scene, object) = scene_with_2d_collider(shape, 3.0);
            let lines = collider2d_lines(scene.data(), &[object]);

            assert_eq!(lines.len(), count, "{shape:?}");
            assert!(lines.iter().all(|line| line.from.z == 3.0 && line.to.z == 3.0), "{shape:?} should be flat at z = 3");
            assert!(collider2d_lines(scene.data(), &[]).is_empty());
        }
    }

    #[test]
    fn a_2d_box_is_outlined_as_a_rectangle_around_its_object() {
        use flux_engine::mivc::Model;

        let (scene, object) = scene_with_2d_collider(Collider2DShape::Box, 0.0);
        let lines = collider2d_lines(scene.data(), &[object]);
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));

        for line in &lines {
            for point in [line.from, line.to] {
                low = low.min(point);
                high = high.max(point);
            }
        }

        // The box is 1 x 1 around the object at (1, 2).
        assert!((low - Vec3::new(0.5, 1.5, 0.0)).length() < 1e-5 && (high - Vec3::new(1.5, 2.5, 0.0)).length() < 1e-5);
    }
}
