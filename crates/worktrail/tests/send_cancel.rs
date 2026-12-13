//! Stopping `mail send` while the mail command waits out its undo-send delay must cancel the send: the signal
//! is passed on to the mail command, the draft stays, and the answer says so. Needs node (the stand-in mail
//! command is upstream's, a Node script), so it is run by test_scripts/parity.sh.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn run(base: &Path, args: &[&str]) -> (i32, String) {
    let out = command(base, args).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

fn command(base: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_worktrail"));
    command.args(args).env_clear().env("PATH", std::env::var("PATH").unwrap_or_default()).env("HOME", base.join("home")).env("TZ", "UTC");
    command.env("WORKTRAIL_ROOT", base.join("root")).env("WORKTRAIL_MAIL_COMMAND", base.join("mail").join("fake-mail.cjs")).current_dir(base.join("cwd"));
    command
}

fn fresh(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("wt-send-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for sub in ["home", "cwd", "mail"] {
        std::fs::create_dir_all(base.join(sub)).unwrap();
    }
    let stand_in = base.join("mail").join("fake-mail.cjs");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test_scripts/fake-mail.cjs"), &stand_in).unwrap();
    std::fs::set_permissions(&stand_in, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    base.canonicalize().unwrap()
}

fn hash_of(answer: &str) -> String {
    let at = answer.find("\"hash\": \"").expect("the draft has a hash");
    answer[at + 9..].chars().take_while(|c| *c != '"').collect()
}

#[test]
#[ignore = "needs node (run test_scripts/parity.sh)"]
fn stopping_a_send_cancels_it() {
    for signal in ["TERM", "INT", "HUP"] {
        let base = fresh(signal);
        assert_eq!(run(&base, &["init"]).0, 0);
        assert_eq!(run(&base, &["node", "add", "/", "Case", "--kind", "project"]).0, 0);
        let (code, made) = run(&base, &["mail", "draft", "Case", "--subject", "Hello", "--recipient", "a@example.com", "--body", "Text"]);
        assert_eq!(code, 0, "{made}");
        let hash = hash_of(&made);
        // With "slow" beside it, the stand-in waits like the undo-send delay and writes "waiting" when it does.
        std::fs::write(base.join("mail").join("slow"), "").unwrap();
        let child = command(&base, &["mail", "send", "Case", "d1", "--confirm", "--hash", &hash]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let started = Instant::now();
        while !base.join("mail").join("waiting").exists() {
            assert!(started.elapsed() < Duration::from_secs(15), "the mail command never started to wait");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(Command::new("kill").args([&format!("-{signal}"), &child.id().to_string()]).status().unwrap().success());
        let out = child.wait_with_output().unwrap();
        let answer = String::from_utf8_lossy(&out.stdout);
        assert!(started.elapsed() < Duration::from_secs(15), "the send was not stopped: it waited out the delay");
        let calls = std::fs::read_to_string(base.join("mail").join("calls.log")).unwrap();
        assert!(!calls.contains("sent d1"), "SIG{signal}: the email went out\n{calls}");
        // The signal that came is the one passed on, as upstream does (`child.kill(signal)` in `mailWith`). The
        // stand-in answers TERM as m365mail does (it cancels and says so); INT and HUP end it at once, which is
        // reported as a failure of the mail command. Upstream was run the same way on 2026-12-12 and answered the
        // same for all three (exit code, answer, calls). Either way nothing went out.
        if signal == "TERM" {
            assert_eq!(out.status.code(), Some(0), "{answer}{}", String::from_utf8_lossy(&out.stderr));
            assert!(answer.contains("\"sent\": false") && answer.contains("\"cancelled\": true"), "{answer}");
            assert!(calls.contains("cancelled d1"), "{calls}");
        } else {
            assert_eq!(out.status.code(), Some(1), "SIG{signal}: {answer}");
            assert!(String::from_utf8_lossy(&out.stderr).contains("drafts send failed: it ended with code null"), "SIG{signal}: this program ended instead of reporting");
        }
        // The draft is still a draft of the node, and can be sent.
        std::fs::remove_file(base.join("mail").join("slow")).unwrap();
        let (code, shown) = run(&base, &["mail", "show", "Case", "d1"]);
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("\"sent\": null"));
        let (code, sent) = run(&base, &["mail", "send", "Case", "d1", "--confirm", "--hash", &hash_of(&shown)]);
        assert!(code == 0 && sent.contains("\"sent\": true"), "{sent}");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
