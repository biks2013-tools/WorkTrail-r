//! The program `worktrail`: one command of the library, its answer printed as JSON.

use serde_json::json;
use std::sync::Arc;
use worktrail::{Engine, Given, Input, Reply, pretty};

fn main() {
    // Arguments in one Unicode form (`Engine::call`): a macOS app passes them decomposed (NFD), while titles typed
    // in a terminal and node.json are composed (NFC).
    let argv: Vec<String> = std::env::args().skip(1).collect();
    // One JSON line on stderr for each step forward, for a caller that shows how far a long command is.
    let told = Arc::new(|step: &str, done: usize, total: usize| eprintln!("{}", json!({ "progress": { "step": step, "done": done, "total": total } })));
    let given = Given { input: Input::Process, progress: Some(told) };
    let code = match Engine::of_process().and_then(|engine| engine.call(&argv, &given)) {
        Ok(Reply::Json(value)) => {
            println!("{}", pretty(&value));
            0
        }
        Ok(Reply::Text(text)) => {
            println!("{text}");
            0
        }
        Ok(Reply::Help(text)) => {
            print!("{text}");
            0
        }
        Err(error) => {
            eprintln!("{}", pretty(&json!({ "error": { "kind": error.kind, "message": error.message } })));
            error.exit_code()
        }
    };
    std::process::exit(code);
}
