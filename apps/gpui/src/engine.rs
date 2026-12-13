//! The door to the tree: `worktrail-view`'s `Commands` over the command line's `Engine`, in process.

use serde_json::Value;
use std::sync::Arc;
use worktrail::{Engine, Given, Input, Progress};
use worktrail_view::commands::{Call, Commands, Error, Step};

pub struct EngineCommands {
    pub engine: Engine,
}

impl Commands for EngineCommands {
    fn run(&self, call: &Call) -> Result<Value, Error> {
        let progress = call.told.clone().map(|told| -> Progress { Arc::new(move |step: &str, done: usize, total: usize| told(Step { step: step.to_string(), done, total })) });
        let given = Given { input: call.input.as_deref().map_or(Input::Nothing, Input::Text), progress };
        self.engine.json(&call.arguments, &given)
    }
}
