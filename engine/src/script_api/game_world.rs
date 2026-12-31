use super::interface::{LogLevel, LogLine, ScriptApi, ScriptRayHit, ScriptTime};
use crate::identity::{AssetUuid, ComponentId};
use crate::input::{InputData, KeyCode, MouseButton};
use crate::inspect::FieldValue;
use crate::math::{Vec2, Vec3};
use crate::physics::PhysicsWorld;
use crate::scene::transform::world_matrix;
use crate::scene::{query, ComponentData, SceneController, SceneModel, TransformData};
use crate::mivc::Model;
use glam::Vec3 as GlamVec3;

/// The real `ScriptApi`: it works on the scene, the physics world, the input and the log of the running game.
/// It only borrows them, for as long as scripts are being called.
pub struct GameWorld<'a> {
    pub scene: &'a mut SceneModel,
    /// None when the game has no physics (then the physics calls do nothing).
    pub physics: Option<&'a mut PhysicsWorld>,
    pub input: &'a InputData,
    pub time: ScriptTime,
    pub logs: &'a mut Vec<LogLine>,
}

fn glam(v: Vec3) -> GlamVec3 {
    GlamVec3::new(v.x, v.y, v.z)
}

fn engine(v: GlamVec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

impl GameWorld<'_> {
    /// The Transform of an object: its component id and a copy of its values.
    fn transform(&self, object: &AssetUuid) -> Option<(ComponentId, TransformData)> {
        query::find_object(&self.scene.data().objects, object)?.components.iter().find_map(|entry| match &entry.data {
            ComponentData::Transform(transform) => Some((entry.id, transform.clone())),
            _ => None,
        })
    }

    fn edit_transform(&mut self, object: &AssetUuid, change: impl FnOnce(&mut TransformData)) -> bool {
        let Some((component, _)) = self.transform(object) else {
            return false;
        };

        let edited = SceneController
            .update_component(self.scene, object, component, |data| {
                if let ComponentData::Transform(transform) = data {
                    change(transform);
                }
            })
            .is_ok();

        if edited {
            self.tell_physics(object);
        }

        edited
    }

    /// The physics world keeps its own copy of where things are, so a script that moves an object tells it.
    fn tell_physics(&mut self, object: &AssetUuid) {
        let Some(world) = world_matrix(&self.scene.data().objects, object) else {
            return;
        };
        let (_, rotation, position) = world.to_scale_rotation_translation();

        if let Some(physics) = self.physics.as_deref_mut() {
            physics.teleport(object, position, Some(rotation));
        }
    }
}

impl ScriptApi for GameWorld<'_> {
    fn log(&mut self, level: LogLevel, object: Option<AssetUuid>, message: &str) {
        self.logs.push(LogLine { level, object, message: message.to_string() });
    }

    fn find_object(&self, name: &str) -> Option<AssetUuid> {
        self.scene.data().objects.iter().find(|object| object.name == name).map(|object| object.uuid)
    }

    fn object_name(&self, object: &AssetUuid) -> Option<String> {
        query::find_object(&self.scene.data().objects, object).map(|found| found.name.clone())
    }

    fn parent(&self, object: &AssetUuid) -> Option<AssetUuid> {
        query::find_object(&self.scene.data().objects, object)?.parent
    }

    fn children(&self, object: &AssetUuid) -> Vec<AssetUuid> {
        query::find_object(&self.scene.data().objects, object).map_or_else(Vec::new, |found| found.children.clone())
    }

    fn is_active(&self, object: &AssetUuid) -> bool {
        query::is_active_in_hierarchy(&self.scene.data().objects, object)
    }

    fn set_active(&mut self, object: &AssetUuid, active: bool) -> bool {
        SceneController.set_active(self.scene, object, active).is_ok()
    }

    fn destroy(&mut self, object: &AssetUuid) -> bool {
        SceneController.destroy_object(self.scene, object).is_ok()
    }

    fn position(&self, object: &AssetUuid) -> Option<Vec3> {
        self.transform(object).map(|(_, transform)| transform.position)
    }

    fn set_position(&mut self, object: &AssetUuid, position: Vec3) -> bool {
        self.edit_transform(object, |transform| transform.position = position)
    }

    fn world_position(&self, object: &AssetUuid) -> Option<Vec3> {
        world_matrix(&self.scene.data().objects, object).map(|matrix| engine(matrix.w_axis.truncate()))
    }

    fn rotation(&self, object: &AssetUuid) -> Option<Vec3> {
        self.transform(object).map(|(_, transform)| transform.rotation)
    }

    fn set_rotation(&mut self, object: &AssetUuid, rotation: Vec3) -> bool {
        self.edit_transform(object, |transform| transform.rotation = rotation)
    }

    fn scale(&self, object: &AssetUuid) -> Option<Vec3> {
        self.transform(object).map(|(_, transform)| transform.scale)
    }

    fn set_scale(&mut self, object: &AssetUuid, scale: Vec3) -> bool {
        self.edit_transform(object, |transform| transform.scale = scale)
    }

    fn time(&self) -> ScriptTime {
        self.time
    }

    fn key_down(&self, key: KeyCode) -> bool {
        self.input.keys_down.contains(&key)
    }

    fn key_pressed(&self, key: KeyCode) -> bool {
        self.input.keys_pressed.contains(&key)
    }

    fn key_released(&self, key: KeyCode) -> bool {
        self.input.keys_released.contains(&key)
    }

    fn mouse_down(&self, button: MouseButton) -> bool {
        self.input.mouse_down.contains(&button)
    }

    fn mouse_pressed(&self, button: MouseButton) -> bool {
        self.input.mouse_pressed.contains(&button)
    }

    fn mouse_position(&self) -> Vec2 {
        self.input.mouse_position
    }

    fn mouse_delta(&self) -> Vec2 {
        self.input.mouse_delta
    }

    fn scroll_delta(&self) -> f32 {
        self.input.scroll_delta
    }

    fn velocity(&self, object: &AssetUuid) -> Option<Vec3> {
        self.physics.as_deref()?.velocity(object).map(engine)
    }

    fn set_velocity(&mut self, object: &AssetUuid, velocity: Vec3) -> bool {
        self.physics.as_deref_mut().map_or(false, |physics| physics.set_velocity(object, glam(velocity)))
    }

    fn add_impulse(&mut self, object: &AssetUuid, impulse: Vec3) -> bool {
        self.physics.as_deref_mut().map_or(false, |physics| physics.add_impulse(object, glam(impulse)))
    }

    fn raycast(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<ScriptRayHit> {
        let hit = self.physics.as_deref()?.raycast(glam(origin), glam(direction), max_distance, false)?;

        Some(ScriptRayHit { object: hit.object, distance: hit.distance, point: engine(hit.point), normal: engine(hit.normal) })
    }

    fn set_character_input(&mut self, object: &AssetUuid, wish_velocity: Vec3, jump_speed: Option<f32>) -> bool {
        self.physics.as_deref_mut().map_or(false, |physics| physics.set_character_input(object, glam(wish_velocity), jump_speed))
    }

    fn is_grounded(&self, object: &AssetUuid) -> bool {
        self.physics.as_deref().and_then(|physics| physics.character_grounded(object)).unwrap_or(false)
    }

    fn script_field(&self, object: &AssetUuid, component: ComponentId, name: &str) -> Option<FieldValue> {
        let found = query::find_object(&self.scene.data().objects, object)?;

        found.components.iter().find(|entry| entry.id == component).and_then(|entry| match &entry.data {
            ComponentData::Script(script) => script.fields.iter().find(|field| field.name == name).map(|field| field.value.clone()),
            _ => None,
        })
    }

    fn set_script_field(&mut self, object: &AssetUuid, component: ComponentId, name: &str, value: FieldValue) -> bool {
        let exists = self.script_field(object, component, name).is_some();

        exists
            && SceneController
                .update_component(self.scene, object, component, |data| {
                    if let ComponentData::Script(script) = data {
                        if let Some(field) = script.fields.iter_mut().find(|field| field.name == name) {
                            field.value = value;
                        }
                    }
                })
                .is_ok()
    }
}
