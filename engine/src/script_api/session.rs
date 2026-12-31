use super::game_world::GameWorld;
use crate::identity::AssetUuid;
use crate::lifecycle::{Dispatch, LifecycleController, LifecycleEvent, LifecycleModel, MouseEventController, MouseTrackerModel, ScriptHost};
use crate::physics::{PhysicsEventKind, StepReport};

/// Runs the script lifecycle for a host: it decides which script method is called when (Awake, OnEnable, Start,
/// FixedUpdate, Update, mouse events, collisions ...) and has the host call it with the `GameWorld`.
///
/// It owns no scene. Every call gets the `GameWorld` to work on, so the editor (Play mode) and a standalone game
/// can both use it.
pub struct ScriptSession<H: ScriptHost> {
    lifecycle: LifecycleModel,
    mouse: MouseTrackerModel,
    host: H,
    hovered: Option<AssetUuid>,
}

impl<H: ScriptHost> ScriptSession<H> {
    pub fn new(host: H) -> Self {
        Self { lifecycle: LifecycleModel::default(), mouse: MouseTrackerModel::default(), host, hovered: None }
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }

    /// The object under the cursor. Picking sets this every frame.
    pub fn set_hovered(&mut self, object: Option<AssetUuid>) {
        self.hovered = object;
    }

    /// Queue an event for the scripts of one object (collisions, triggers, animation events ...).
    /// It is delivered by the next call that flushes events (`update` or `deliver_physics`).
    pub fn queue_event(&mut self, object: AssetUuid, event: LifecycleEvent) {
        LifecycleController.queue_object_event(&mut self.lifecycle, object, event);
    }

    fn run(&mut self, list: Vec<Dispatch>, world: &mut GameWorld) {
        for item in &list {
            self.host.invoke(item, world);
        }
    }

    /// Notices new, switched on, switched off and removed scripts and calls Awake, OnEnable, Start, OnDisable, OnDestroy.
    pub fn sync(&mut self, world: &mut GameWorld) {
        let list = LifecycleController.sync(&mut self.lifecycle, world.scene);

        self.run(list, world);
    }

    fn send_to_running(&mut self, event: LifecycleEvent, world: &mut GameWorld) {
        let list = LifecycleController.dispatch_to_running(&self.lifecycle, &event);

        self.run(list, world);
    }

    /// Before every physics step: sync, then FixedUpdate.
    pub fn fixed_update(&mut self, world: &mut GameWorld) {
        self.sync(world);
        self.send_to_running(LifecycleEvent::FixedUpdate, world);
    }

    /// Every frame: sync, mouse events, Update, OnIK, LateUpdate.
    pub fn update(&mut self, world: &mut GameWorld) {
        self.sync(world);

        MouseEventController.update(&mut self.mouse, &mut self.lifecycle, world.input, self.hovered);

        let queued = LifecycleController.flush_object_events(&mut self.lifecycle);

        self.run(queued, world);
        self.send_to_running(LifecycleEvent::Update, world);
        self.send_to_running(LifecycleEvent::OnIK { layer: 0 }, world);
        self.send_to_running(LifecycleEvent::LateUpdate, world);
    }

    /// After the frame is drawn (or about to be): OnPreRender.
    pub fn render(&mut self, world: &mut GameWorld) {
        self.send_to_running(LifecycleEvent::OnPreRender, world);
    }

    /// After a physics step: tells the scripts of both objects about every collision and trigger that started or ended
    /// (`OnCollisionEnter`, `OnTriggerExit`, ...) and about everything still touching (`OnCollisionStay`, `OnTriggerStay`).
    pub fn deliver_physics(&mut self, report: &StepReport, world: &mut GameWorld) {
        for event in &report.events {
            let (for_a, for_b) = match event.kind {
                PhysicsEventKind::CollisionEnter => (LifecycleEvent::OnCollisionEnter { other: event.b }, LifecycleEvent::OnCollisionEnter { other: event.a }),
                PhysicsEventKind::CollisionExit => (LifecycleEvent::OnCollisionExit { other: event.b }, LifecycleEvent::OnCollisionExit { other: event.a }),
                PhysicsEventKind::TriggerEnter => (LifecycleEvent::OnTriggerEnter { other: event.b }, LifecycleEvent::OnTriggerEnter { other: event.a }),
                PhysicsEventKind::TriggerExit => (LifecycleEvent::OnTriggerExit { other: event.b }, LifecycleEvent::OnTriggerExit { other: event.a }),
            };

            self.queue_event(event.a, for_a);
            self.queue_event(event.b, for_b);
        }

        for (a, b) in &report.touching {
            self.queue_event(*a, LifecycleEvent::OnCollisionStay { other: *b });
            self.queue_event(*b, LifecycleEvent::OnCollisionStay { other: *a });
        }

        for (a, b) in &report.in_triggers {
            self.queue_event(*a, LifecycleEvent::OnTriggerStay { other: *b });
            self.queue_event(*b, LifecycleEvent::OnTriggerStay { other: *a });
        }

        let list = LifecycleController.flush_object_events(&mut self.lifecycle);

        self.run(list, world);
    }

    /// Send an event to every running script (focus, pause, ...).
    pub fn broadcast(&mut self, event: LifecycleEvent, world: &mut GameWorld) {
        let list = LifecycleController.broadcast(&self.lifecycle, &event);

        self.run(list, world);
    }

    /// The game closes: OnApplicationQuit, then OnDisable and OnDestroy for every script.
    pub fn shutdown(&mut self, world: &mut GameWorld) {
        let list = LifecycleController.shutdown(&mut self.lifecycle);

        self.run(list, world);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{IdController, IdRegistryModel};
    use crate::input::{InputData, KeyCode};
    use crate::inspect::{FieldEntry, FieldValue};
    use crate::math::Vec3;
    use crate::mivc::Model;
    use crate::physics::{PhysicsSettings, PhysicsWorld};
    use crate::scene::{ComponentData, ObjectPreset, SceneController, SceneModel, ScriptData};
    use crate::script_api::{LogLevel, LogLine, NativeHost, ScriptApi, ScriptTime};

    const FRAME: f32 = 1.0 / 60.0;

    /// A small game to run scripts in.
    struct Game {
        scene: SceneModel,
        ids: IdRegistryModel,
        logs: Vec<LogLine>,
        input: InputData,
        time: ScriptTime,
        physics: Option<PhysicsWorld>,
    }

    impl Game {
        fn new() -> Self {
            let mut ids = IdRegistryModel::default();
            let scene = SceneController.create_scene(&mut ids, "Test");

            Self { scene, ids, logs: Vec::new(), input: InputData::default(), time: ScriptTime::default(), physics: None }
        }

        fn script(&mut self) -> AssetUuid {
            IdController.new_uuid(&mut self.ids)
        }

        fn object_with(&mut self, name: &str, data: ScriptData) -> AssetUuid {
            let object = SceneController.create_object(&mut self.scene, &mut self.ids, name, None).unwrap();

            SceneController.add_component(&mut self.scene, &mut self.ids, &object, ComponentData::Script(data)).unwrap();
            object
        }

        fn with_world(&mut self, session: &mut ScriptSession<NativeHost>, work: impl FnOnce(&mut ScriptSession<NativeHost>, &mut GameWorld)) {
            let mut world = GameWorld {
                scene: &mut self.scene,
                physics: self.physics.as_mut(),
                input: &self.input,
                time: self.time,
                logs: &mut self.logs,
            };

            work(session, &mut world);
        }

        fn update(&mut self, session: &mut ScriptSession<NativeHost>) {
            self.with_world(session, |session, world| session.update(world));
        }

        fn messages(&self) -> Vec<&str> {
            self.logs.iter().map(|line| line.message.as_str()).collect()
        }

        fn position_of(&self, object: &AssetUuid) -> Vec3 {
            let found = crate::scene::query::find_object(&self.scene.data().objects, object).unwrap();

            match &found.components[0].data {
                ComponentData::Transform(transform) => transform.position,
                other => panic!("expected a transform, got {other:?}"),
            }
        }
    }

    #[test]
    fn a_script_gets_its_lifecycle_in_order_and_can_write_to_the_log() {
        let mut game = Game::new();
        let script = game.script();
        let object = game.object_with("Player", ScriptData::new(script, true));
        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| api.log(LogLevel::Info, Some(dispatch.object), dispatch.event.name()));

        let mut session = ScriptSession::new(host);

        game.update(&mut session);

        assert_eq!(game.messages(), vec!["Awake", "OnEnable", "Start", "Update", "OnIK", "LateUpdate"]);
        assert!(game.logs.iter().all(|line| line.object == Some(object) && line.level == LogLevel::Info));
    }

    #[test]
    fn a_script_moves_its_own_object() {
        let mut game = Game::new();
        let script = game.script();
        let object = game.object_with("Mover", ScriptData::new(script, true));
        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| {
            if dispatch.event == crate::lifecycle::LifecycleEvent::Update {
                let at = api.position(&dispatch.object).unwrap();

                api.set_position(&dispatch.object, Vec3::new(at.x + 1.0, at.y, at.z));
            }
        });

        let mut session = ScriptSession::new(host);

        for _ in 0..3 {
            game.update(&mut session);
        }

        assert_eq!(game.position_of(&object), Vec3::new(3.0, 0.0, 0.0));
    }

    #[test]
    fn a_script_reads_keys_and_time() {
        let mut game = Game::new();
        let script = game.script();

        game.object_with("Reader", ScriptData::new(script, true));
        game.input.keys_down.insert(KeyCode::Space);
        game.time = ScriptTime { delta: 0.016, fixed_delta: 1.0 / 60.0, elapsed: 2.5, frame: 7 };

        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| {
            if dispatch.event == crate::lifecycle::LifecycleEvent::Update {
                let space = api.key_down(KeyCode::Space);
                let enter = api.key_down(KeyCode::Enter);

                api.log(LogLevel::Info, None, &format!("space {space}, enter {enter}, at {:.1} s, frame {}", api.time().elapsed, api.time().frame));
            }
        });

        let mut session = ScriptSession::new(host);

        game.update(&mut session);

        assert_eq!(game.messages(), vec!["space true, enter false, at 2.5 s, frame 7"]);
    }

    #[test]
    fn a_script_finds_other_objects_and_switches_them_off() {
        let mut game = Game::new();
        let script = game.script();

        game.object_with("Player", ScriptData::new(script, true));

        let enemy = SceneController.create_object(&mut game.scene, &mut game.ids, "Enemy", None).unwrap();
        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| {
            if dispatch.event == crate::lifecycle::LifecycleEvent::Start {
                assert_eq!(api.find_object("Nobody"), None);

                let enemy = api.find_object("Enemy").unwrap();

                assert_eq!(api.object_name(&enemy).as_deref(), Some("Enemy"));
                assert!(api.set_active(&enemy, false));
            }
        });

        let mut session = ScriptSession::new(host);

        game.update(&mut session);

        assert!(!crate::scene::query::find_object(&game.scene.data().objects, &enemy).unwrap().active);
    }

    #[test]
    fn a_script_reads_and_changes_its_own_fields() {
        let mut game = Game::new();
        let script = game.script();
        let data = ScriptData {
            script,
            enabled: true,
            fields: vec![FieldEntry { name: "speed".to_string(), value: FieldValue::Float(5.0) }],
        };
        let object = game.object_with("Fielded", data);
        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| {
            if dispatch.event == crate::lifecycle::LifecycleEvent::Start {
                let Some(FieldValue::Float(speed)) = api.script_field(&dispatch.object, dispatch.component, "speed") else {
                    panic!("no speed field");
                };

                assert!(api.set_script_field(&dispatch.object, dispatch.component, "speed", FieldValue::Float(speed + 1.0)));
                assert!(!api.set_script_field(&dispatch.object, dispatch.component, "missing", FieldValue::Float(1.0)));
                assert_eq!(api.script_field(&dispatch.object, dispatch.component, "missing"), None);
            }
        });

        let mut session = ScriptSession::new(host);

        game.update(&mut session);

        let found = crate::scene::query::find_object(&game.scene.data().objects, &object).unwrap();

        match &found.components[1].data {
            ComponentData::Script(script) => assert_eq!(script.fields[0].value, FieldValue::Float(6.0)),
            other => panic!("expected a script, got {other:?}"),
        }
    }

    #[test]
    fn collisions_reach_the_scripts_of_both_objects_with_the_other_one() {
        let mut game = Game::new();
        let script = game.script();
        let ground = SceneController.create_from_preset(&mut game.scene, &mut game.ids, ObjectPreset::Floor, None).unwrap();
        let cube = SceneController.create_from_preset(&mut game.scene, &mut game.ids, ObjectPreset::PhysicsCube, None).unwrap();

        for object in [ground, cube] {
            SceneController.add_component(&mut game.scene, &mut game.ids, &object, ComponentData::Script(ScriptData::new(script, true))).unwrap();
        }

        game.physics = Some(PhysicsWorld::from_scene(game.scene.data(), PhysicsSettings::default()));

        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| {
            if let crate::lifecycle::LifecycleEvent::OnCollisionEnter { other } = &dispatch.event {
                let me = api.object_name(&dispatch.object).unwrap();
                let them = api.object_name(other).unwrap();

                api.log(LogLevel::Info, Some(dispatch.object), &format!("{me} hit {them}"));
            }
        });

        let mut session = ScriptSession::new(host);

        // Scripts have to be running before events can reach them.
        game.update(&mut session);

        for _ in 0..180 {
            let report = game.physics.as_mut().unwrap().step_report(FRAME);

            game.with_world(&mut session, |session, world| session.deliver_physics(&report, world));
        }

        let messages = game.messages();

        assert!(messages.contains(&"Physics Cube hit Floor"), "{messages:?}");
        assert!(messages.contains(&"Floor hit Physics Cube"), "{messages:?}");
    }

    #[test]
    fn moving_an_object_in_a_script_moves_its_body_in_the_physics_world() {
        let mut game = Game::new();
        let script = game.script();
        let cube = SceneController.create_from_preset(&mut game.scene, &mut game.ids, ObjectPreset::PhysicsCube, None).unwrap();

        SceneController.add_component(&mut game.scene, &mut game.ids, &cube, ComponentData::Script(ScriptData::new(script, true))).unwrap();
        game.physics = Some(PhysicsWorld::from_scene(game.scene.data(), PhysicsSettings::default()));

        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| {
            if dispatch.event == crate::lifecycle::LifecycleEvent::Start {
                api.set_position(&dispatch.object, Vec3::new(0.0, 20.0, 0.0));
                api.set_velocity(&dispatch.object, Vec3::new(0.0, 0.0, 0.0));
            }
        });

        let mut session = ScriptSession::new(host);

        game.update(&mut session);

        let body = game.physics.as_ref().unwrap().body_position(&cube).unwrap();

        assert!((body - glam::Vec3::new(0.0, 20.0, 0.0)).length() < 1e-4, "{body:?}");
        assert_eq!(game.position_of(&cube), Vec3::new(0.0, 20.0, 0.0));
    }

    #[test]
    fn physics_calls_do_nothing_when_the_game_has_no_physics_and_scripts_without_a_handler_are_ignored() {
        let mut game = Game::new();
        let script = game.script();
        let other = game.script();
        let object = game.object_with("Quiet", ScriptData::new(script, true));

        game.object_with("Silent", ScriptData::new(other, true));

        let mut host = NativeHost::new();

        host.register(script, |dispatch, api| {
            if dispatch.event == crate::lifecycle::LifecycleEvent::Start {
                let results = (
                    api.set_velocity(&dispatch.object, Vec3::X),
                    api.add_impulse(&dispatch.object, Vec3::X),
                    api.velocity(&dispatch.object).is_none(),
                    api.raycast(Vec3::ZERO, Vec3::Z, 10.0).is_none(),
                    api.is_grounded(&dispatch.object),
                    api.set_character_input(&dispatch.object, Vec3::X, None),
                );

                api.log(LogLevel::Warning, Some(dispatch.object), &format!("{results:?}"));
            }
        });

        assert!(host.has(&script) && !host.has(&other) && !host.is_empty());

        let mut session = ScriptSession::new(host);

        game.update(&mut session);

        assert_eq!(game.messages(), vec!["(false, false, true, true, false, false)"]);
        assert_eq!(game.logs[0].object, Some(object));
        assert_eq!(game.logs[0].level, LogLevel::Warning);
    }
}
