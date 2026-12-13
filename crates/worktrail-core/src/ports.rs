//! What the core asks of the world around it, so that a test can give it something fixed
//! (docs/design/project-design.md, section 6). More ports come with the modules that need them.

use jiff::{Timestamp, ZonedDateTime};

/// The time.
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
    /// The same moment on the user's wall clock.
    fn local(&self, at: Timestamp) -> ZonedDateTime;
}

/// New ids for nodes.
pub trait Ids: Send + Sync {
    /// Eight random bytes.
    fn random(&self) -> [u8; 8];
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }

    fn local(&self, at: Timestamp) -> ZonedDateTime {
        at.to_zoned_datetime(jiff::tz::TimeZone::system())
    }
}

pub struct SystemIds;

impl Ids for SystemIds {
    fn random(&self) -> [u8; 8] {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).expect("the system gives random bytes");
        bytes
    }
}

/// A moment as upstream writes it (`Date.toISOString()`): UTC, milliseconds.
pub fn iso(at: Timestamp) -> String {
    let ms = at.as_millisecond();
    let whole = Timestamp::from_millisecond(ms).unwrap_or(at);
    whole.strftime("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// A file's time as upstream writes it.
pub fn iso_of(time: std::time::SystemTime) -> String {
    match Timestamp::try_from(time) {
        Ok(at) => iso(at),
        Err(_) => String::new(),
    }
}

/// What the mail command left when it ended.
#[derive(Debug, Clone, Default)]
pub struct MailRun {
    /// Its exit code; none when a signal ended it.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Why the mail command did not run at all.
#[derive(Debug, Clone)]
pub enum MailFailure {
    /// There is no such program.
    NotFound,
    Other(String),
}

/// The mail command (m365mail, or a program that answers the same way): the only way the core reaches the
/// mailbox. What it is asked is decided in the core (`emails`, `mailbox_folder`, `outgoing`); this only runs it.
pub trait Mail: Send + Sync {
    /// Runs `command` with `args`, gives it `input` on its standard input (nothing when none) and waits for
    /// it. With `cancellable`, stopping this program while it waits must stop the command too (a send waits
    /// out its undo-send delay: nothing may go out after the user stopped it).
    fn run(&self, command: &str, args: &[String], input: Option<&str>, cancellable: bool) -> std::result::Result<MailRun, MailFailure>;

    /// Waits before a call is tried again.
    fn pause(&self, milliseconds: u64);
}

/// The port of a context that was given none: every call fails.
pub struct NoMail;

impl Mail for NoMail {
    fn run(&self, _: &str, _: &[String], _: Option<&str>, _: bool) -> std::result::Result<MailRun, MailFailure> {
        Err(MailFailure::Other("this program was started without a way to run the mail command".to_string()))
    }

    fn pause(&self, _: u64) {}
}

/// Why a program of the machine gave nothing.
#[derive(Debug, Clone)]
pub enum ToolFailure {
    /// There is no such program.
    NotFound,
    /// It was stopped after the time it is given.
    TimedOut,
    /// It ran and failed: what it said.
    Failed(String),
}

/// Draws an SVG picture (a diagram) as a PNG, for the Word and PowerPoint files that hold it. On macOS, Quick
/// Look; a machine without a drawer says so with `available`.
pub trait Svg: Send + Sync {
    fn available(&self) -> bool;
    /// The drawing centred in a square of `side` pixels, as a PNG; none when no picture was made.
    fn draw(&self, file: &str, side: u32) -> std::result::Result<Option<Vec<u8>>, ToolFailure>;
}

/// Makes a PDF of an Office document: LibreOffice's `soffice`, with its own profile, writing into `out_dir`.
pub trait Renderer: Send + Sync {
    fn to_pdf(&self, soffice: &str, profile: &str, out_dir: &str, file: &str) -> std::result::Result<(), ToolFailure>;
}

/// Reads PDF files: pictures of pages and the text of pages. On macOS, PDFKit.
pub trait Pdf: Send + Sync {
    /// Draws the pages named (from 1) as `<dir>/page-NNN.png`, `width` pixels wide; a page that is not there is
    /// skipped. Answers how many pages the file has.
    fn draw(&self, pdf: &str, dir: &str, pages: &[usize], width: u32) -> std::result::Result<usize, ToolFailure>;
    /// The text of every page of each file, none for a file that is not a PDF; none at all when nothing could
    /// be read. `scratch` is a file it may write and must leave removed.
    fn texts(&self, pdfs: &[String], scratch: &str) -> Option<Vec<Option<Vec<String>>>>;
    /// Draws pages as JPEG files `width` pixels wide. `triples`: a PDF, the number of a page (from 1), the file
    /// to write of it, and so on. A machine that cannot draw says so; fakes need not know of it.
    fn covers(&self, _width: u32, _triples: &[String]) -> std::result::Result<(), ToolFailure> {
        Err(ToolFailure::NotFound)
    }
}

/// The ports of a context that was given none: nothing can be drawn or read.
pub struct NoMachine;

impl Svg for NoMachine {
    fn available(&self) -> bool {
        false
    }

    fn draw(&self, _: &str, _: u32) -> std::result::Result<Option<Vec<u8>>, ToolFailure> {
        Err(ToolFailure::NotFound)
    }
}

impl Renderer for NoMachine {
    fn to_pdf(&self, _: &str, _: &str, _: &str, _: &str) -> std::result::Result<(), ToolFailure> {
        Err(ToolFailure::NotFound)
    }
}

impl Pdf for NoMachine {
    fn draw(&self, _: &str, _: &str, _: &[usize], _: u32) -> std::result::Result<usize, ToolFailure> {
        Err(ToolFailure::NotFound)
    }

    fn texts(&self, _: &[String], _: &str) -> Option<Vec<Option<Vec<String>>>> {
        None
    }
}

/// What a reader of PDFs wrote as JSON (`[[page, …] | null, …]`), for an implementation of `Pdf` that gets it
/// that way; none when it is not that.
pub fn pages_from_json(text: &str) -> Option<Vec<Option<Vec<String>>>> {
    serde_json::from_str(text).ok()
}

/// A program to run and wait for.
pub struct Run<'a> {
    pub program: &'a str,
    pub args: &'a [String],
    /// What it reads on its standard input; nothing when none.
    pub input: Option<&'a str>,
    /// The whole environment it gets; none: this program's own.
    pub env: Option<&'a [(String, String)]>,
    /// Added to that environment.
    pub more: &'a [(String, String)],
    pub cwd: Option<&'a str>,
    /// Stopped when it has not ended after this long.
    pub timeout_ms: Option<u64>,
}

impl<'a> Run<'a> {
    pub fn new(program: &'a str, args: &'a [String]) -> Run<'a> {
        Run { program, args, input: None, env: None, more: &[], cwd: None, timeout_ms: None }
    }
}

/// What a program left when it ended.
#[derive(Debug, Clone, Default)]
pub struct Ran {
    /// Its exit code; none when it did not start, was stopped or a signal ended it.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    /// Why it did not start or was stopped, as the system names it: "ENOENT", "EACCES", "ETIMEDOUT".
    pub error: Option<String>,
}

/// Other programs: the assistant's (Node), a skill's scripts, a terminal, untype studio. What each is asked is
/// decided in the core; this only runs it.
pub trait Programs: Send + Sync {
    /// Whether the path is a file this user may run.
    fn executable(&self, path: &str) -> bool;
    fn run(&self, run: &Run) -> Ran;
    /// Starts a program and leaves it running on its own, what it says going to the file `log` (made anew, the
    /// user's only). It is watched for `wait_ms`: its exit code when it ended within that, the reason when it
    /// could not be started, none when it is still running.
    fn start(&self, program: &str, args: &[String], log: &str, wait_ms: u64) -> Option<std::result::Result<i32, String>>;
}

/// The port of a context that was given none: nothing runs.
pub struct NoPrograms;

impl Programs for NoPrograms {
    fn executable(&self, _: &str) -> bool {
        false
    }

    fn run(&self, _: &Run) -> Ran {
        Ran { error: Some("ENOENT".to_string()), ..Default::default() }
    }

    fn start(&self, _: &str, _: &[String], _: &str, _: u64) -> Option<std::result::Result<i32, String>> {
        Some(Err("this program was started without a way to run other programs".to_string()))
    }
}
