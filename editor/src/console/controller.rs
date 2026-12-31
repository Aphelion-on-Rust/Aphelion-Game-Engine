use super::interface::{ConsoleLine, MAX_LINES};
use super::model::ConsoleModel;
use flux_engine::mivc::{Controller, Model};
use flux_engine::scene::{query, SceneData};
use flux_engine::script_api::{LogLevel, LogLine};

pub struct ConsoleController;

impl Controller for ConsoleController {}

impl ConsoleController {
    /// Adds the lines scripts wrote. The name of each object is looked up in `scene` now.
    pub fn append(&self, model: &mut ConsoleModel, lines: Vec<LogLine>, scene: &SceneData) {
        if lines.is_empty() {
            return;
        }

        let data = self.write(model);

        for line in lines {
            let source = line.object.and_then(|object| query::find_object(&scene.objects, &object)).map(|found| found.name.clone());

            data.lines.push(ConsoleLine { level: line.level, source, message: line.message });
        }

        if data.lines.len() > MAX_LINES {
            let extra = data.lines.len() - MAX_LINES;

            data.lines.drain(..extra);
        }
    }

    /// A line from the editor itself (no object).
    pub fn say(&self, model: &mut ConsoleModel, level: LogLevel, message: &str) {
        self.write(model).lines.push(ConsoleLine { level, source: None, message: message.to_string() });
    }

    pub fn clear(&self, model: &mut ConsoleModel) {
        self.write(model).lines.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::query::count;
    use flux_engine::identity::IdRegistryModel;
    use flux_engine::scene::SceneController;

    #[test]
    fn lines_get_the_name_of_the_object_that_wrote_them_and_can_be_cleared() {
        let mut ids = IdRegistryModel::default();
        let mut scene = SceneController.create_scene(&mut ids, "Test");
        let hero = SceneController.create_object(&mut scene, &mut ids, "Hero", None).unwrap();
        let mut console = ConsoleModel::default();

        ConsoleController.append(
            &mut console,
            vec![
                LogLine { level: LogLevel::Info, object: Some(hero), message: "hello".to_string() },
                LogLine { level: LogLevel::Error, object: None, message: "broken".to_string() },
            ],
            flux_engine::mivc::Model::data(&scene),
        );

        assert_eq!(console.data().lines[0].source.as_deref(), Some("Hero"));
        assert_eq!(console.data().lines[1].source, None);
        assert_eq!((count(console.data(), LogLevel::Info), count(console.data(), LogLevel::Error), count(console.data(), LogLevel::Warning)), (1, 1, 0));

        ConsoleController.clear(&mut console);
        assert!(console.data().lines.is_empty());
    }

    #[test]
    fn the_oldest_lines_are_dropped_when_there_are_too_many() {
        let mut console = ConsoleModel::default();

        for number in 0..(MAX_LINES + 5) {
            ConsoleController.say(&mut console, LogLevel::Info, &number.to_string());
        }

        // `say` does not trim, `append` does: one more append brings it down to the limit.
        let scene = SceneController.create_scene(&mut IdRegistryModel::default(), "Test");

        ConsoleController.append(&mut console, vec![LogLine { level: LogLevel::Info, object: None, message: "last".to_string() }], flux_engine::mivc::Model::data(&scene));

        assert_eq!(console.data().lines.len(), MAX_LINES);
        assert_eq!(console.data().lines.last().unwrap().message, "last");
        assert_eq!(console.data().lines[0].message, "6");
    }
}
