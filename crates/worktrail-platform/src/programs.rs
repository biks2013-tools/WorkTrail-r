//! The port `Programs` on a real machine: another program run and waited for, or started and left running.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use worktrail_core::ports::{Programs, Ran, Run};

/// Why a program could not be started, as the system names it.
fn reason(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "ENOENT".to_string(),
        std::io::ErrorKind::PermissionDenied => "EACCES".to_string(),
        _ => error.to_string(),
    }
}

pub struct SystemPrograms;

impl Programs for SystemPrograms {
    fn executable(&self, path: &str) -> bool {
        let Ok(meta) = std::fs::metadata(path) else { return false };
        if !meta.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            let Ok(c_path) = std::ffi::CString::new(path) else { return false };
            // SAFETY: `c_path` is a valid C string that lives through the call.
            unsafe { libc::access(c_path.as_ptr(), libc::X_OK) == 0 }
        }
        #[cfg(not(unix))]
        {
            true
        }
    }

    fn run(&self, run: &Run) -> Ran {
        let mut command = Command::new(run.program);
        command.args(run.args).stdin(if run.input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(env) = run.env {
            command.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
        }
        command.envs(run.more.iter().map(|(k, v)| (k, v)));
        if let Some(cwd) = run.cwd {
            command.current_dir(cwd);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => return Ran { error: Some(reason(&error)), ..Default::default() },
        };
        // What it reads is written, and what it writes is read, beside the waiting: a full pipe never holds it.
        let writer = child.stdin.take().map(|mut pipe| {
            let input = run.input.unwrap_or_default().to_string();
            std::thread::spawn(move || {
                let _ = pipe.write_all(input.as_bytes());
            })
        });
        let reader = |pipe: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                if let Some(mut pipe) = pipe {
                    let _ = pipe.read_to_end(&mut bytes);
                }
                String::from_utf8_lossy(&bytes).into_owned()
            })
        };
        let out = reader(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let err = reader(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let started = Instant::now();
        let mut error = None;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if run.timeout_ms.is_some_and(|limit| started.elapsed() >= Duration::from_millis(limit)) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    error = Some("ETIMEDOUT".to_string());
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(failure) => {
                    error = Some(failure.to_string());
                    break None;
                }
            }
        };
        if let Some(writer) = writer {
            let _ = writer.join();
        }
        Ran { code: status.and_then(|s| s.code()), stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default(), error }
    }

    fn start(&self, program: &str, args: &[String], log: &str, wait_ms: u64) -> Option<Result<i32, String>> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = match options.open(log) {
            Ok(file) => file,
            Err(error) => return Some(Err(error.to_string())),
        };
        let both = match file.try_clone() {
            Ok(both) => both,
            Err(error) => return Some(Err(error.to_string())),
        };
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::null()).stdout(file).stderr(both);
        #[cfg(unix)]
        {
            // A group of its own, so that it goes on when this program and its terminal end.
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => return Some(Err(format!("spawn {program} {}", reason(&error)))),
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Some(Ok(status.code().unwrap_or(1))),
                Ok(None) if started.elapsed() >= Duration::from_millis(wait_ms) => return None,
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(error) => return Some(Err(error.to_string())),
            }
        }
    }
}
