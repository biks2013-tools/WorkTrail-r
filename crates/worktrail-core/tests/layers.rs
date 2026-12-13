//! The core stays what the design says it is (docs/design/project-design.md, section 3.2, rule 1): nothing under
//! it is a user interface, an async runtime or a bridge to another language.

use std::process::Command;

#[test]
fn nothing_under_the_core_is_a_user_interface_or_a_runtime() {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "-p", "worktrail-core", "--edges", "normal", "--prefix", "none", "--format", "{p}"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let listed = String::from_utf8_lossy(&out.stdout);
    let names: Vec<&str> = listed.lines().filter_map(|line| line.split_whitespace().next()).collect();
    assert!(names.contains(&"worktrail-contract"), "the list of crates was not read:\n{listed}");
    for forbidden in ["gpui", "gpui_platform", "gpui-kit", "wry", "tokio", "async-std", "smol", "uniffi", "worktrail", "worktrail-view", "worktrail-gpui", "worktrail-platform"] {
        assert!(!names.contains(&forbidden), "worktrail-core depends on {forbidden}");
    }
}

/// The view logic (section 5) may stand on the core and the contract only: not on the platform (it would start
/// programs), not on the command line, not on a user interface, a runtime or a bridge. What it needs of those it
/// is given through its own traits (`Commands`, `Store`, `Agent`, `Clock`).
#[test]
fn the_view_logic_stands_on_the_core_and_the_contract_only() {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "-p", "worktrail-view", "--edges", "normal", "--prefix", "none", "--format", "{p}"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let listed = String::from_utf8_lossy(&out.stdout);
    let names: Vec<&str> = listed.lines().filter_map(|line| line.split_whitespace().next()).collect();
    assert!(names.contains(&"worktrail-core") && names.contains(&"worktrail-contract"), "the list of crates was not read:\n{listed}");
    for forbidden in ["gpui", "gpui_platform", "gpui-kit", "wry", "tokio", "async-std", "smol", "uniffi", "worktrail", "worktrail-gpui", "worktrail-platform", "ureq", "rustls"] {
        assert!(!names.contains(&forbidden), "worktrail-view depends on {forbidden}");
    }
    // Nothing in it reads the process's own state or starts a program: those are the application's to give.
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../worktrail-view/src");
    let mut files = vec![sources];
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for forbidden in ["env::var", "env::home_dir", "env::current_dir", "env::args", "process::Command", "Command::new", "Timestamp::now", "Zoned::now", "SystemTime::now", "Instant::now", "std::net", "TcpStream"] {
            assert!(!text.contains(forbidden), "{} uses {forbidden}", path.display());
        }
    }
}
