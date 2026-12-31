use flux_engine::input::InputData;
use flux_engine::physics::{PhysicsSettings, PhysicsWorld};
use flux_engine::scene::{ComponentData, SceneData, SceneModel};
use flux_engine::script_api::{GameWorld, LogLevel, LogLine, NativeHost, ScriptSession, ScriptTime};

/// Everything that runs while playing and is not saved data: the physics world, the scripts and what they wrote to
/// the log. The app holds it from Play to Stop.
pub struct PlayRuntime {
    pub physics: PhysicsWorld,
    pub scripts: ScriptSession<NativeHost>,
    /// The keys and mouse as the game sees them. The app copies the editor's input here every frame.
    pub keys: InputData,
    logs: Vec<LogLine>,
    pub(super) frame: u64,
}

impl PlayRuntime {
    /// Builds the physics world from the scene. Scripts have no host yet (the C# host comes in step 9b), so if the scene has
    /// scripts a warning goes to the log.
    pub fn new(scene: &SceneData) -> Self {
        let scripts = scene
            .objects
            .iter()
            .flat_map(|object| &object.components)
            .filter(|entry| matches!(&entry.data, ComponentData::Script(script) if script.enabled))
            .count();
        let host = NativeHost::new();
        let mut logs = Vec::new();

        if scripts > 0 && host.is_empty() {
            logs.push(LogLine {
                level: LogLevel::Warning,
                object: None,
                message: format!("{scripts} script(s) in the scene, but there is no script host installed yet, so they do not run."),
            });
        }

        Self {
            physics: PhysicsWorld::from_scene(scene, PhysicsSettings::default()),
            scripts: ScriptSession::new(host),
            keys: InputData::default(),
            logs,
            frame: 0,
        }
    }

    /// What was written to the log since it was last taken.
    pub fn take_logs(&mut self) -> Vec<LogLine> {
        std::mem::take(&mut self.logs)
    }

    /// Calls `work` with the scripts and the world they act on (the scene, the physics, the keys, the log).
    pub fn with_world<R>(&mut self, scene: &mut SceneModel, time: ScriptTime, work: impl FnOnce(&mut ScriptSession<NativeHost>, &mut GameWorld) -> R) -> R {
        let mut world = GameWorld { scene, physics: Some(&mut self.physics), input: &self.keys, time, logs: &mut self.logs };

        work(&mut self.scripts, &mut world)
    }
}
