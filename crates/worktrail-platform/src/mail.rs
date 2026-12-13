//! The `Mail` port as a program that is run: m365mail, or one that answers the same way.
//!
//! A send waits out the mail command's undo-send delay. Stopping this program in that time must stop the mail
//! command too, or the email would go out after the user stopped it. So while such a call waits, the signals
//! that stop a program (TERM, INT, HUP) are passed on to the mail command instead of ending this one; the mail
//! command cancels the send and says so, and that is what this program then reports. Port of the `forward` of
//! upstream's `mailWith` (src/outgoing.ts). On Windows nothing is passed on (there are no such signals).

use std::io::Write;
use std::process::{Command, Stdio};
use worktrail_core::ports::{Mail, MailFailure, MailRun};

pub struct ProcessMail;

impl Mail for ProcessMail {
    fn run(&self, command: &str, args: &[String], input: Option<&str>, cancellable: bool) -> Result<MailRun, MailFailure> {
        let _watch = cancellable.then(forward::Watch::start);
        let mut child = match Command::new(command).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() {
            Ok(child) => child,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(MailFailure::NotFound),
            Err(error) => return Err(MailFailure::Other(error.to_string())),
        };
        if cancellable {
            forward::child(child.id());
        }
        // The input is written beside the reading of the answer, so that neither waits for the other.
        let mut stdin = child.stdin.take();
        let input = input.unwrap_or("").to_string();
        let writer = std::thread::spawn(move || {
            if let Some(stdin) = stdin.as_mut() {
                let _ = stdin.write_all(input.as_bytes());
            }
            drop(stdin);
        });
        let out = child.wait_with_output().map_err(|error| MailFailure::Other(error.to_string()))?;
        let _ = writer.join();
        Ok(MailRun { code: out.status.code(), stdout: String::from_utf8_lossy(&out.stdout).into_owned(), stderr: String::from_utf8_lossy(&out.stderr).into_owned() })
    }

    fn pause(&self, milliseconds: u64) {
        std::thread::sleep(std::time::Duration::from_millis(milliseconds));
    }
}

#[cfg(unix)]
mod forward {
    use std::sync::atomic::{AtomicI32, Ordering};

    /// The mail command that is waited for; 0 when there is none yet.
    static CHILD: AtomicI32 = AtomicI32::new(0);
    /// A signal that came before the mail command's id was known; 0 when none did.
    static EARLY: AtomicI32 = AtomicI32::new(0);

    const SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];

    /// Only passes the signal on (`kill` may be called from a signal handler).
    extern "C" fn pass(signal: libc::c_int) {
        let child = CHILD.load(Ordering::SeqCst);
        if child > 0 {
            // SAFETY: `kill` is async-signal-safe and is given the id of a child this program started and still
            // waits for.
            unsafe { libc::kill(child, signal) };
        } else {
            EARLY.store(signal, Ordering::SeqCst);
        }
    }

    /// While this lives, the stopping signals are passed on instead of ending the program.
    pub struct Watch;

    impl Watch {
        pub fn start() -> Watch {
            CHILD.store(0, Ordering::SeqCst);
            EARLY.store(0, Ordering::SeqCst);
            for signal in SIGNALS {
                // SAFETY: `pass` is an `extern "C"` function that only reads and writes atomics and calls `kill`.
                unsafe { libc::signal(signal, pass as extern "C" fn(libc::c_int) as libc::sighandler_t) };
            }
            Watch
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            CHILD.store(0, Ordering::SeqCst);
            for signal in SIGNALS {
                // SAFETY: puts back what a program starts with.
                unsafe { libc::signal(signal, libc::SIG_DFL) };
            }
        }
    }

    /// The mail command is running: signals go to it from here on, and one that came just before does now.
    pub fn child(id: u32) {
        let Ok(id) = i32::try_from(id) else { return };
        CHILD.store(id, Ordering::SeqCst);
        let early = EARLY.swap(0, Ordering::SeqCst);
        if early != 0 {
            // SAFETY: as in `pass`.
            unsafe { libc::kill(id, early) };
        }
    }
}

#[cfg(not(unix))]
mod forward {
    pub struct Watch;

    impl Watch {
        pub fn start() -> Watch {
            Watch
        }
    }

    pub fn child(_: u32) {}
}
