//! The Console panel: the lines scripts wrote to the log. Errors are red, warnings yellow.

use crate::console::query::count;
use crate::ui::commands::UiCommand;
use crate::ui::models::EditorModels;
use eframe::egui;
use flux_engine::mivc::Model;
use flux_engine::script_api::LogLevel;

pub fn show(ui: &mut egui::Ui, models: &EditorModels, commands: &mut Vec<UiCommand>) {
    let data = models.console.data();

    ui.horizontal(|ui| {
        if ui.button("Clear").clicked() {
            commands.push(UiCommand::ConsoleClear);
        }

        ui.weak(format!(
            "{} messages, {} warnings, {} errors",
            count(data, LogLevel::Info),
            count(data, LogLevel::Warning),
            count(data, LogLevel::Error)
        ));
    });
    ui.separator();

    if data.lines.is_empty() {
        ui.weak("Nothing yet. What scripts write with Debug.Log shows up here while the game is playing.");
        return;
    }

    egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
        for line in &data.lines {
            let color = match line.level {
                LogLevel::Info => ui.visuals().text_color(),
                LogLevel::Warning => egui::Color32::from_rgb(230, 190, 60),
                LogLevel::Error => egui::Color32::from_rgb(235, 90, 80),
            };
            let text = match &line.source {
                Some(source) => format!("[{source}] {}", line.message),
                None => line.message.clone(),
            };

            ui.label(egui::RichText::new(text).color(color));
        }
    });
}
