use super::interface::ConsoleData;
use flux_engine::script_api::LogLevel;

/// How many lines there are of a level.
pub fn count(data: &ConsoleData, level: LogLevel) -> usize {
    data.lines.iter().filter(|line| line.level == level).count()
}
