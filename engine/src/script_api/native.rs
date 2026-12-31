use super::interface::ScriptApi;
use crate::identity::AssetUuid;
use crate::lifecycle::{Dispatch, ScriptHost};
use std::collections::HashMap;

/// A function that handles the events of one script.
pub type NativeScript = Box<dyn FnMut(&Dispatch, &mut dyn ScriptApi)>;

/// A script host for scripts written in Rust. A script is a function you register for a script asset: it is called
/// for every event of every instance of that script (the dispatch says which object, component and event).
/// Scripts with no registered function are ignored.
///
/// It is used by the tests, and by a game that wants a few scripts written in Rust.
/// The C# host (step 9b) does the same job for C# classes.
#[derive(Default)]
pub struct NativeHost {
    scripts: HashMap<AssetUuid, NativeScript>,
}

impl NativeHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers (or replaces) the function for a script asset.
    pub fn register(&mut self, script: AssetUuid, handler: impl FnMut(&Dispatch, &mut dyn ScriptApi) + 'static) {
        self.scripts.insert(script, Box::new(handler));
    }

    pub fn has(&self, script: &AssetUuid) -> bool {
        self.scripts.contains_key(script)
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }
}

impl ScriptHost for NativeHost {
    fn invoke(&mut self, dispatch: &Dispatch, api: &mut dyn ScriptApi) {
        if let Some(handler) = self.scripts.get_mut(&dispatch.script) {
            handler(dispatch, api);
        }
    }
}
