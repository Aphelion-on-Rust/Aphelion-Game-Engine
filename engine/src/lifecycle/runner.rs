use super::interface::{Dispatch, LifecycleEvent};
use crate::game_loop::{FrameContext, LoopCallbacks};
use crate::identity::AssetUuid;
use crate::input::InputData;
use crate::scene::SceneModel;
use crate::script_api::{GameWorld, LogLine, ScriptApi, ScriptSession, ScriptTime};

/// Carries out a Dispatch: calls the real script method. `api` is what the script can do (see `script_api`).
/// The C# host (step 9b) implements this for C# classes, `NativeHost` for Rust functions. Tests use a recorder.
pub trait ScriptHost {
    fn invoke(&mut self, dispatch: &Dispatch, api: &mut dyn ScriptApi);
}

/// Plugs scripts into the game loop. Give it to `GameLoop::tick` as the callbacks.
/// It owns the scene the scripts work on (and no physics). The editor's Play mode uses a `ScriptSession` directly.
///
/// Per frame it does:
///   fixed_update: sync, FixedUpdate
///   update:       sync, mouse events, Update, OnIK, LateUpdate
///   render:       OnPreRender
pub struct ScriptRunner<H: ScriptHost> {
    scene: SceneModel,
    session: ScriptSession<H>,
    logs: Vec<LogLine>,
    time: ScriptTime,
}

impl<H: ScriptHost> ScriptRunner<H> {
    pub fn new(scene: SceneModel, host: H) -> Self {
        Self { scene, session: ScriptSession::new(host), logs: Vec::new(), time: ScriptTime::default() }
    }

    pub fn scene(&self) -> &SceneModel {
        &self.scene
    }

    /// Controllers use this to change the scene while the game runs.
    pub fn scene_mut(&mut self) -> &mut SceneModel {
        &mut self.scene
    }

    pub fn host(&self) -> &H {
        self.session.host()
    }

    /// What the scripts wrote to the log since it was last taken.
    pub fn take_logs(&mut self) -> Vec<LogLine> {
        std::mem::take(&mut self.logs)
    }

    /// The object under the cursor. Picking sets this every frame (physics step).
    pub fn set_hovered(&mut self, object: Option<AssetUuid>) {
        self.session.set_hovered(object);
    }

    /// Queue an event for one object (collisions, triggers, animation events ...).
    pub fn queue_event(&mut self, object: AssetUuid, event: LifecycleEvent) {
        self.session.queue_event(object, event);
    }

    /// Works with the game world as it is (no physics) and gives it to `work`.
    fn with_world(&mut self, input: &InputData, time: ScriptTime, work: impl FnOnce(&mut ScriptSession<H>, &mut GameWorld)) {
        let mut world = GameWorld { scene: &mut self.scene, physics: None, input, time, logs: &mut self.logs };

        work(&mut self.session, &mut world);
    }

    /// Send an event to every running script (focus, pause, ...).
    pub fn broadcast(&mut self, event: LifecycleEvent) {
        let time = self.time;

        self.with_world(&InputData::default(), time, |session, world| session.broadcast(event, world));
    }

    /// Call when the game closes.
    pub fn shutdown(&mut self) {
        let time = self.time;

        self.with_world(&InputData::default(), time, |session, world| session.shutdown(world));
    }

    fn script_time(context: &FrameContext) -> ScriptTime {
        ScriptTime {
            delta: context.delta() as f32,
            fixed_delta: context.fixed_delta() as f32,
            elapsed: context.time.data().elapsed_seconds as f32,
            frame: context.time.data().frame_count,
        }
    }
}

impl<H: ScriptHost> LoopCallbacks for ScriptRunner<H> {
    fn fixed_update(&mut self, context: &FrameContext) {
        self.time = Self::script_time(context);
        self.with_world(context.input.data(), self.time, |session, world| session.fixed_update(world));
    }

    fn update(&mut self, context: &FrameContext) {
        self.time = Self::script_time(context);
        self.with_world(context.input.data(), self.time, |session, world| session.update(world));
    }

    fn render(&mut self, context: &FrameContext) {
        self.time = Self::script_time(context);
        self.with_world(context.input.data(), self.time, |session, world| session.render(world));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_loop::GameLoop;
    use crate::gc::GcModel;
    use crate::identity::{IdController, IdRegistryModel};
    use crate::input::{InputController, InputModel, MouseButton};
    use crate::scene::{ComponentData, SceneController, ScriptData};
    use crate::time::TimeModel;

    #[derive(Default)]
    struct Recorder {
        calls: Vec<&'static str>,
    }

    impl ScriptHost for Recorder {
        fn invoke(&mut self, dispatch: &Dispatch, _api: &mut dyn ScriptApi) {
            self.calls.push(dispatch.event.name());
        }
    }

    struct World {
        runner: ScriptRunner<Recorder>,
        object: AssetUuid,
        ids: IdRegistryModel,
        time: TimeModel,
        input: InputModel,
        gc: GcModel,
        game_loop: GameLoop,
    }

    impl World {
        fn new() -> Self {
            let mut ids = IdRegistryModel::default();
            let mut scene = SceneController.create_scene(&mut ids, "Test");
            let object = SceneController.create_object(&mut scene, &mut ids, "Player", None).unwrap();
            let script = IdController.new_uuid(&mut ids);
            let component = ComponentData::Script(ScriptData::new(script, true));

            SceneController.add_component(&mut scene, &mut ids, &object, component).unwrap();

            World {
                runner: ScriptRunner::new(scene, Recorder::default()),
                object,
                ids,
                time: TimeModel::default(),
                input: InputModel::default(),
                gc: GcModel::default(),
                game_loop: GameLoop::new(),
            }
        }

        /// Runs one frame of 0.02 seconds (enough for exactly one fixed step).
        fn frame(&mut self) {
            self.game_loop.tick_with_delta(0.02, &mut self.time, &mut self.input, &mut self.gc, &mut self.runner);
        }

        fn calls(&mut self) -> Vec<&'static str> {
            std::mem::take(&mut self.runner.session.host_mut().calls)
        }
    }

    #[test]
    fn first_frame_runs_the_whole_lifecycle_in_order() {
        let mut world = World::new();
        world.frame();

        assert_eq!(
            world.calls(),
            vec![
                "Awake", "OnEnable", "Start", "FixedUpdate", "Update", "OnIK", "LateUpdate", "OnPreRender"
            ]
        );
    }

    #[test]
    fn later_frames_only_run_the_frame_events() {
        let mut world = World::new();
        world.frame();
        world.calls();

        world.frame();

        assert_eq!(world.calls(), vec!["FixedUpdate", "Update", "OnIK", "LateUpdate", "OnPreRender"]);
    }

    #[test]
    fn a_switched_off_object_stops_getting_updates() {
        let mut world = World::new();
        world.frame();
        world.calls();

        let object = world.object;
        SceneController.set_active(world.runner.scene_mut(), &object, false).unwrap();
        world.frame();

        assert_eq!(world.calls(), vec!["OnDisable"]);
    }

    #[test]
    fn destroying_the_object_ends_with_on_destroy() {
        let mut world = World::new();
        world.frame();
        world.calls();

        let object = world.object;
        SceneController.destroy_object(world.runner.scene_mut(), &object).unwrap();
        world.frame();

        assert_eq!(world.calls(), vec!["OnDisable", "OnDestroy"]);
    }

    #[test]
    fn a_mouse_press_on_the_hovered_object_reaches_the_script() {
        let mut world = World::new();
        world.frame();
        world.calls();

        world.runner.set_hovered(Some(world.object));
        InputController.mouse_button_event(&mut world.input, MouseButton::Left, true);
        world.frame();

        let calls = world.calls();

        assert!(calls.contains(&"OnMouseEnter"));
        assert!(calls.contains(&"OnMouseDown"));
    }

    #[test]
    fn shutdown_sends_quit_disable_destroy() {
        let mut world = World::new();
        world.frame();
        world.calls();

        world.runner.shutdown();

        assert_eq!(world.calls(), vec!["OnApplicationQuit", "OnDisable", "OnDestroy"]);
        let _ = &world.ids;
    }
}
