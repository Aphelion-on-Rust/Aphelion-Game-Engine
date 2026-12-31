use flux_engine::mivc::Interface;
use flux_engine::script_api::LogLevel;
use serde::{Deserialize, Serialize};

/// More lines than this and the oldest are dropped.
pub const MAX_LINES: usize = 1000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConsoleLine {
    pub level: LogLevel,
    /// The name of the object whose script wrote it (looked up when the line was added, so it survives the object).
    pub source: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConsoleData {
    pub lines: Vec<ConsoleLine>,
}

impl Interface for ConsoleData {
    const FORMAT: &'static str = "console";
    const VERSION: u32 = 1;
}
