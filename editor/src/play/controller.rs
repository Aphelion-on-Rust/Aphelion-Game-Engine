use super::interface::{PlayInput, PlayState, FIXED_STEP, JUMP_SPEED, MAX_STEPS_PER_FRAME, WALK_SPEED};
use super::model::PlayModel;
use super::runtime::PlayRuntime;
use flux_engine::math::Vec3 as SceneVec3;
use flux_engine::mivc::{Controller, Model};
use flux_engine::physics::{PhysicsEvent, PhysicsEventKind, PhysicsWorld};
use flux_engine::scene::transform::world_matrix;
use flux_engine::scene::{query, ComponentData, SceneController, SceneData, SceneModel};
use flux_engine::script_api::ScriptTime;
use flux_grp::glam::{EulerRot, Mat4, Quat, Vec3};

pub struct PlayController;

impl Controller for PlayController {}

impl PlayController {
    /// Saves a copy of the scene and builds what runs while playing from it (physics, scripts). The app keeps it until Stop.
    pub fn start(&self, play: &mut PlayModel, scene: &SceneModel) -> PlayRuntime {
        let data = self.write(play);

        data.state = PlayState::Playing;
        data.snapshot = Some(scene.data().clone());
        data.elapsed = 0.0;
        data.accumulator = 0.0;
        data.last_event.clear();

        PlayRuntime::new(scene.data())
    }

    pub fn toggle_pause(&self, play: &mut PlayModel) {
        let data = self.write(play);

        data.state = match data.state {
            PlayState::Playing => PlayState::Paused,
            PlayState::Paused => PlayState::Playing,
            PlayState::Stopped => PlayState::Stopped,
        };
    }

    /// Puts the scene back exactly as it was when Play was pressed.
    pub fn stop(&self, play: &mut PlayModel, scene: &mut SceneModel) {
        let snapshot = self.write(play).snapshot.take();

        if let Some(saved) = snapshot {
            *self.write(scene) = saved;
        }

        let data = self.write(play);

        data.state = PlayState::Stopped;
        data.elapsed = 0.0;
        data.accumulator = 0.0;
        data.last_event.clear();
    }

    /// How the scripts see the clock right now.
    fn script_time(play: &PlayModel, dt: f32, frame: u64) -> ScriptTime {
        ScriptTime { delta: dt, fixed_delta: FIXED_STEP, elapsed: play.data().elapsed, frame }
    }

    /// Stops the game properly: scripts get OnApplicationQuit, OnDisable and OnDestroy, then the scene is put back.
    pub fn finish(&self, play: &mut PlayModel, scene: &mut SceneModel, runtime: &mut PlayRuntime) {
        let time = Self::script_time(play, 0.0, runtime.frame);

        runtime.with_world(scene, time, |scripts, world| scripts.shutdown(world));
        self.stop(play, scene);
    }

    /// Moves time forward by `dt` seconds and puts the new positions into the scene. Per fixed step: the scripts' FixedUpdate,
    /// the physics step, the new positions into the scene, then the collision and trigger events to the scripts. Once per
    /// frame: Update, LateUpdate and OnPreRender. `input` is what the keys say, every character follows it.
    /// Does nothing unless playing. A very long frame is cut short (see `MAX_STEPS_PER_FRAME`).
    pub fn advance(&self, play: &mut PlayModel, scene: &mut SceneModel, runtime: &mut PlayRuntime, dt: f32, input: PlayInput) -> Vec<PhysicsEvent> {
        if play.data().state != PlayState::Playing {
            return Vec::new();
        }

        for character in runtime.physics.characters() {
            let wish = Vec3::new(input.x, 0.0, input.z).clamp_length_max(1.0) * WALK_SPEED;

            runtime.physics.set_character_input(&character, wish, input.jump.then_some(JUMP_SPEED));
        }

        self.write(play).accumulator += dt.clamp(0.0, 0.1);

        let mut steps = 0;
        let mut events = Vec::new();

        while play.data().accumulator >= FIXED_STEP && steps < MAX_STEPS_PER_FRAME {
            let time = Self::script_time(play, dt, runtime.frame);

            runtime.with_world(scene, time, |scripts, world| scripts.fixed_update(world));

            let report = runtime.physics.step_report(FIXED_STEP);

            self.apply_positions(scene, &runtime.physics);
            runtime.with_world(scene, time, |scripts, world| scripts.deliver_physics(&report, world));
            events.extend(report.events);

            let data = self.write(play);

            data.accumulator -= FIXED_STEP;
            data.elapsed += FIXED_STEP;
            steps += 1;
        }

        // Behind by more than we can catch up: forget the rest instead of falling further behind.
        if play.data().accumulator >= FIXED_STEP {
            self.write(play).accumulator = 0.0;
        }

        let time = Self::script_time(play, dt, runtime.frame);

        runtime.with_world(scene, time, |scripts, world| {
            scripts.update(world);
            scripts.render(world);
        });
        runtime.frame += 1;

        if let Some(last) = events.last() {
            let text = describe(scene.data(), last);

            self.write(play).last_event = text;
        }

        events
    }

    /// Writes where the bodies are, and how they are turned, into the Transforms. The world gives positions and
    /// turns in the world, a Transform wants them inside its parent. A Transform turns by Euler angles in degrees.
    fn apply_positions(&self, scene: &mut SceneModel, world: &PhysicsWorld) {
        for (object, position, rotation) in world.poses() {
            let objects = &scene.data().objects;
            let Some(found) = query::find_object(objects, &object) else {
                continue;
            };
            let Some(transform) = found.components.iter().find(|entry| matches!(entry.data, ComponentData::Transform(_))) else {
                continue;
            };

            let component = transform.id;
            let parent = found.parent.and_then(|parent| world_matrix(objects, &parent)).unwrap_or(Mat4::IDENTITY);
            let local = parent.inverse().transform_point3(position);
            let parent_turn = if parent.to_scale_rotation_translation().0.min_element().abs() > 1e-6 { parent.to_scale_rotation_translation().1 } else { Quat::IDENTITY };
            let (turn_y, turn_x, turn_z) = (parent_turn.inverse() * rotation).to_euler(EulerRot::YXZ);
            let (turn_x, turn_y, turn_z) = (turn_x.to_degrees(), turn_y.to_degrees(), turn_z.to_degrees());
            let unchanged = match &transform.data {
                ComponentData::Transform(current) => {
                    (current.position.x - local.x).abs() < 1e-6
                        && (current.position.y - local.y).abs() < 1e-6
                        && (current.position.z - local.z).abs() < 1e-6
                        && (current.rotation.x - turn_x).abs() < 1e-4
                        && (current.rotation.y - turn_y).abs() < 1e-4
                        && (current.rotation.z - turn_z).abs() < 1e-4
                }
                _ => true,
            };

            if unchanged {
                continue;
            }

            let _ = SceneController.update_component(scene, &object, component, |data| {
                if let ComponentData::Transform(transform) = data {
                    transform.position = SceneVec3::new(local.x, local.y, local.z);
                    transform.rotation = SceneVec3::new(turn_x, turn_y, turn_z);
                }
            });
        }
    }
}

/// One line about an event, with the names of the objects.
fn describe(scene: &SceneData, event: &PhysicsEvent) -> String {
    let name = |object| query::find_object(&scene.objects, &object).map_or("?".to_string(), |found| found.name.clone());
    let what = match event.kind {
        PhysicsEventKind::CollisionEnter => "Hit",
        PhysicsEventKind::CollisionExit => "Apart",
        PhysicsEventKind::TriggerEnter => "Trigger enter",
        PhysicsEventKind::TriggerExit => "Trigger exit",
    };

    format!("{what}: {} / {}", name(event.a), name(event.b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::interface::PlayData;
    use crate::play::query::{in_play_mode, is_running, label};
    use flux_engine::identity::{AssetUuid, IdRegistryModel};
    use flux_engine::scene::ObjectPreset;

    fn scene_with_physics() -> (SceneModel, IdRegistryModel, AssetUuid) {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");

        SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Floor, None).unwrap();

        let cube = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::PhysicsCube, None).unwrap();

        (scene, ids, cube)
    }

    fn height(scene: &SceneModel, object: &AssetUuid) -> f32 {
        let found = query::find_object(&scene.data().objects, object).unwrap();

        match &found.components[0].data {
            ComponentData::Transform(transform) => transform.position.y,
            other => panic!("expected a transform, got {other:?}"),
        }
    }

    fn play_for(controller: &PlayController, play: &mut PlayModel, scene: &mut SceneModel, world: &mut PlayRuntime, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            controller.advance(play, scene, world, 1.0 / 60.0, PlayInput::default());
        }
    }

    #[test]
    fn the_cube_falls_in_the_scene_while_playing_and_stop_puts_everything_back() {
        let (mut scene, _ids, cube) = scene_with_physics();
        let before = scene.data().clone();
        let mut play = PlayModel::default();
        let mut world = PlayController.start(&mut play, &scene);

        assert!(is_running(play.data()) && in_play_mode(play.data()));

        play_for(&PlayController, &mut play, &mut scene, &mut world, 3.0);

        // It fell from 5 to rest on the floor (half the cube above y = 0).
        assert!((height(&scene, &cube) - 0.5).abs() < 0.05, "rests at {}", height(&scene, &cube));
        assert!(play.data().elapsed > 2.9);

        PlayController.stop(&mut play, &mut scene);

        assert_eq!(scene.data(), &before);
        assert!(!in_play_mode(play.data()));
        assert_eq!(play.data(), &PlayData::default());
    }

    #[test]
    fn a_paused_game_does_not_move_and_resuming_continues() {
        let (mut scene, _ids, cube) = scene_with_physics();
        let mut play = PlayModel::default();
        let mut world = PlayController.start(&mut play, &scene);

        play_for(&PlayController, &mut play, &mut scene, &mut world, 0.5);

        let paused_at = height(&scene, &cube);

        PlayController.toggle_pause(&mut play);
        assert_eq!(label(play.data()), "Paused at 0.5 s");
        play_for(&PlayController, &mut play, &mut scene, &mut world, 0.5);
        assert_eq!(height(&scene, &cube), paused_at);

        PlayController.toggle_pause(&mut play);
        play_for(&PlayController, &mut play, &mut scene, &mut world, 0.5);
        assert!(height(&scene, &cube) < paused_at);
    }

    #[test]
    fn a_long_frame_is_cut_short_instead_of_freezing_the_game() {
        let (mut scene, _ids, _cube) = scene_with_physics();
        let mut play = PlayModel::default();
        let mut world = PlayController.start(&mut play, &scene);

        PlayController.advance(&mut play, &mut scene, &mut world, 5.0, PlayInput::default()); // a frame that lasted 5 seconds

        // At most 5 steps of 1/60 s were made, and the time that could not be caught up is forgotten.
        assert!((play.data().elapsed - 5.0 / 60.0).abs() < 1e-4, "elapsed {}", play.data().elapsed);
        assert_eq!(play.data().accumulator, 0.0);
    }

    #[test]
    fn nothing_moves_unless_playing() {
        let (mut scene, _ids, cube) = scene_with_physics();
        let mut play = PlayModel::default();
        let mut world = PlayRuntime::new(scene.data());
        let start = height(&scene, &cube);

        play_for(&PlayController, &mut play, &mut scene, &mut world, 1.0);

        assert_eq!(height(&scene, &cube), start);
        assert_eq!(label(play.data()), "Stopped");
    }

    #[test]
    fn a_child_of_a_moved_parent_keeps_its_position_inside_the_parent() {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");

        SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Floor, None).unwrap();

        let parent = SceneController.create_object(&mut scene, &mut ids, "Parent", None).unwrap();
        let component = query::find_object(&scene.data().objects, &parent).unwrap().components[0].id;

        SceneController
            .update_component(&mut scene, &parent, component, |data| {
                if let ComponentData::Transform(transform) = data {
                    transform.position = SceneVec3::new(3.0, 0.0, 2.0);
                }
            })
            .unwrap();

        let child = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::PhysicsCube, Some(parent)).unwrap();
        let mut play = PlayModel::default();
        let mut world = PlayController.start(&mut play, &scene);

        play_for(&PlayController, &mut play, &mut scene, &mut world, 3.0);

        let found = query::find_object(&scene.data().objects, &child).unwrap();

        match &found.components[0].data {
            ComponentData::Transform(transform) => {
                // It fell straight down inside its parent: x and z are unchanged, y is the height above the parent (at y = 0).
                assert!(transform.position.x.abs() < 0.01 && transform.position.z.abs() < 0.01, "{:?}", transform.position);
                assert!((transform.position.y - 0.5).abs() < 0.05);
            }
            other => panic!("expected a transform, got {other:?}"),
        }
    }

    #[test]
    fn events_are_described_with_the_names_of_the_objects() {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let ball = SceneController.create_object(&mut scene, &mut ids, "Ball", None).unwrap();
        let zone = SceneController.create_object(&mut scene, &mut ids, "Zone", None).unwrap();
        let text = describe(scene.data(), &PhysicsEvent { kind: PhysicsEventKind::TriggerEnter, a: ball, b: zone });

        assert_eq!(text, "Trigger enter: Ball / Zone");
    }

    #[test]
    fn a_tilted_cube_falls_over_in_the_scene_and_its_rotation_is_written_into_the_transform() {
        let (mut scene, _ids, cube) = scene_with_physics();
        let component = query::find_object(&scene.data().objects, &cube).unwrap().components[0].id;

        SceneController
            .update_component(&mut scene, &cube, component, |data| {
                if let ComponentData::Transform(transform) = data {
                    transform.rotation = SceneVec3::new(0.0, 0.0, 30.0);
                }
            })
            .unwrap();

        let mut play = PlayModel::default();
        let mut world = PlayController.start(&mut play, &scene);

        play_for(&PlayController, &mut play, &mut scene, &mut world, 4.0);

        let found = query::find_object(&scene.data().objects, &cube).unwrap();

        match &found.components[0].data {
            ComponentData::Transform(transform) => {
                // Lying flat on a face: turned by a multiple of 90 degrees around Z (and not at all around the others).
                let flat = ((transform.rotation.z % 90.0) + 90.0) % 90.0;

                assert!(flat < 2.0 || flat > 88.0, "turned {:?}", transform.rotation);
                assert!(transform.rotation.x.abs() < 2.0 && transform.rotation.y.abs() < 2.0, "{:?}", transform.rotation);
            }
            other => panic!("expected a transform, got {other:?}"),
        }
    }

    #[test]
    fn the_keys_walk_and_jump_every_character_and_the_position_is_written_into_the_scene() {
        let (mut scene, mut ids, _cube) = scene_with_physics();
        let hero = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Character, None).unwrap();
        let mut play = PlayModel::default();
        let mut world = PlayController.start(&mut play, &scene);

        // Let it land (the preset stands at z = -3, away from the cube that lands in the middle), then hold "right" (D)
        // for one second.
        play_for(&PlayController, &mut play, &mut scene, &mut world, 1.0);

        let start = position(&scene, &hero);

        for _ in 0..60 {
            PlayController.advance(&mut play, &mut scene, &mut world, 1.0 / 60.0, PlayInput { x: 1.0, z: 0.0, jump: false });
        }

        let walked = position(&scene, &hero);

        assert!((walked.0 - start.0 - WALK_SPEED).abs() < 0.3, "walked from {start:?} to {walked:?}");

        // Pressing Space once lifts it off the ground.
        PlayController.advance(&mut play, &mut scene, &mut world, 1.0 / 60.0, PlayInput { x: 0.0, z: 0.0, jump: true });

        for _ in 0..15 {
            PlayController.advance(&mut play, &mut scene, &mut world, 1.0 / 60.0, PlayInput::default());
        }

        assert!(position(&scene, &hero).1 > walked.1 + 0.5, "it should be in the air");

        // Diagonal walking is not faster than straight walking.
        let before = position(&scene, &hero);

        for _ in 0..30 {
            PlayController.advance(&mut play, &mut scene, &mut world, 1.0 / 60.0, PlayInput { x: -1.0, z: 1.0, jump: false });
        }

        let after = position(&scene, &hero);
        let flat = ((after.0 - before.0).powi(2) + (after.2 - before.2).powi(2)).sqrt();

        assert!(flat < WALK_SPEED * 0.5 * 1.1, "walked {flat} in half a second");
    }

    fn position(scene: &SceneModel, object: &AssetUuid) -> (f32, f32, f32) {
        let found = query::find_object(&scene.data().objects, object).unwrap();

        match &found.components[0].data {
            ComponentData::Transform(transform) => (transform.position.x, transform.position.y, transform.position.z),
            other => panic!("expected a transform, got {other:?}"),
        }
    }

    #[test]
    fn a_2d_box_falls_in_play_mode_and_keeps_its_z_and_stays_in_the_plane() {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");

        SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Floor2D, None).unwrap();

        let square = SceneController.create_from_preset(&mut scene, &mut ids, ObjectPreset::Physics2DBox, None).unwrap();
        let mut play = PlayModel::default();
        let mut world = PlayController.start(&mut play, &scene);

        play_for(&PlayController, &mut play, &mut scene, &mut world, 3.0);

        let found = query::find_object(&scene.data().objects, &square).unwrap();

        match &found.components[0].data {
            ComponentData::Transform(transform) => {
                // The floor's top is at y = -1.8, so the box (1 high) rests with its middle at -1.3.
                assert!((transform.position.y + 1.3).abs() < 0.05, "{:?}", transform.position);
                assert_eq!(transform.position.z, 0.0);
                assert!(transform.rotation.x.abs() < 0.5 && transform.rotation.y.abs() < 0.5, "{:?}", transform.rotation);
            }
            other => panic!("expected a transform, got {other:?}"),
        }
    }

    #[test]
    fn scripts_run_in_play_mode_and_get_their_end_events_when_it_stops() {
        use flux_engine::identity::IdController;
        use flux_engine::scene::ScriptData;
        use flux_engine::script_api::{LogLevel, ScriptApi};

        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let hero = SceneController.create_object(&mut scene, &mut ids, "Hero", None).unwrap();
        let script = IdController.new_uuid(&mut ids);

        SceneController.add_component(&mut scene, &mut ids, &hero, ComponentData::Script(ScriptData::new(script, true))).unwrap();

        let mut play = PlayModel::default();
        let mut runtime = PlayController.start(&mut play, &scene);

        // Nothing can run the script yet, and the log says so.
        let first = runtime.take_logs();

        assert_eq!(first.len(), 1);
        assert_eq!(first[0].level, LogLevel::Warning);
        assert!(first[0].message.contains("no script host"), "{}", first[0].message);

        // With a host for the script, its events come in the order of the lifecycle.
        runtime.scripts.host_mut().register(script, |dispatch, api| api.log(LogLevel::Info, Some(dispatch.object), dispatch.event.name()));

        for _ in 0..2 {
            PlayController.advance(&mut play, &mut scene, &mut runtime, 1.0 / 60.0, PlayInput::default());
        }

        let events: Vec<String> = runtime.take_logs().into_iter().map(|line| line.message).collect();

        assert_eq!(&events[0..4], ["Awake", "OnEnable", "Start", "FixedUpdate"]);
        assert!(events.contains(&"Update".to_string()) && events.contains(&"LateUpdate".to_string()) && events.contains(&"OnPreRender".to_string()));

        // Stop: the scripts are told, then the scene is put back.
        PlayController.finish(&mut play, &mut scene, &mut runtime);

        let ending: Vec<String> = runtime.take_logs().into_iter().map(|line| line.message).collect();

        assert_eq!(ending, ["OnApplicationQuit", "OnDisable", "OnDestroy"]);
        assert!(!in_play_mode(play.data()));
    }

    #[test]
    fn a_script_that_moves_an_object_in_play_mode_is_undone_by_stop() {
        use flux_engine::identity::IdController;
        use flux_engine::scene::ScriptData;
        use flux_engine::script_api::ScriptApi;

        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let hero = SceneController.create_object(&mut scene, &mut ids, "Hero", None).unwrap();
        let script = IdController.new_uuid(&mut ids);

        SceneController.add_component(&mut scene, &mut ids, &hero, ComponentData::Script(ScriptData::new(script, true))).unwrap();

        let before = scene.data().clone();
        let mut play = PlayModel::default();
        let mut runtime = PlayController.start(&mut play, &scene);

        runtime.scripts.host_mut().register(script, |dispatch, api| {
            if dispatch.event == flux_engine::lifecycle::LifecycleEvent::Update {
                let at = api.position(&dispatch.object).unwrap();

                api.set_position(&dispatch.object, SceneVec3::new(at.x + 1.0, at.y, at.z));
            }
        });

        for _ in 0..5 {
            PlayController.advance(&mut play, &mut scene, &mut runtime, 1.0 / 60.0, PlayInput::default());
        }

        assert_eq!(position(&scene, &hero).0, 5.0);

        PlayController.finish(&mut play, &mut scene, &mut runtime);
        assert_eq!(scene.data(), &before);
    }
}
