//! Port of src/decks.ts: presentation decks made with the nbg-design skill (`deck build`, `deck export`,
//! `deck shots`). The deck's HTML is written by whoever asks (the assistant, by the skill's instructions), with
//! tokens where the images go; the skill's own scripts finish it. This is the one place where something of a
//! skill is run, the user's decision of 2026-11-24 (upstream's P-102): only the scripts named here, of this one
//! skill, with arguments the tool builds itself, on a copy of the deck in a temporary folder. Nothing else of a
//! skill is ever run.
//!
//! Upstream runs the scripts with the Node that runs upstream itself. This program is not run by Node, so which
//! Node to use is the setting `WORKTRAIL_APP_NODE`, asked for where a script is started: an error naming it when
//! it is not set.

use crate::brand;
use crate::documents::{find_document, put_document};
use crate::errors::{Error, Result};
use crate::hash::sha1_hex;
use crate::paths::{SEP, basename, exists, extname, join};
use crate::ports::{Programs, Run};
use crate::skills::{SKILL_FILE, skills_dir};
use crate::store::TreeNode;
use crate::text::{js_re, js_trim};
use serde_json::{Value, json};

const SKILL: &str = "nbg-design";
pub const DECK_THEMES: [&str; 4] = ["nbg", "biks2013", "aihub", "instrument"];

/// The scripts of the skill that are run: these and no other.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Embed,
    Menu,
    Verify,
    Pdf,
    Pptx,
    Shots,
}

impl Step {
    fn script(self) -> &'static str {
        match self {
            Step::Embed => "scripts/embed-assets.mjs",
            Step::Menu => "scripts/add-deck-menu.mjs",
            Step::Verify => "scripts/verify-deck.mjs",
            Step::Pdf => "scripts/export-pdf.mjs",
            Step::Pptx => "scripts/export-pptx.mjs",
            Step::Shots => "scripts/screenshot-deck.mjs",
        }
    }
}

/// What the scripts answer when the machine has no Chrome, Chromium or Edge.
const NO_BROWSER: i32 = 3;

/// What runs the scripts.
pub struct Scripts<'a> {
    pub programs: &'a dyn Programs,
    pub tool_dir: &'a str,
    /// The Node that runs them: asked only when a script is about to run.
    pub node: &'a dyn Fn() -> Result<String>,
}

fn real(path: &str) -> Result<String> {
    Ok(std::fs::canonicalize(path)?.to_string_lossy().into_owned())
}

fn script(tool_dir: &str, step: Step) -> Result<String> {
    let link = join(&skills_dir(tool_dir), SKILL);
    if !exists(&join(&link, SKILL_FILE)) {
        return Err(Error::usage(format!("Decks need the {SKILL} skill, which is not installed. Add it with: {} skill add <its folder>", brand::EXECUTABLE)));
    }
    let folder = real(&link)?;
    let file = join(&folder, step.script());
    if !exists(&file) || !real(&file)?.starts_with(&format!("{folder}{SEP}")) {
        return Err(Error::usage(format!("The {SKILL} skill has no {} ({folder}): it is not the skill this command was made for.", step.script())));
    }
    Ok(file)
}

struct Ran {
    ok: bool,
    code: Option<i32>,
    output: String,
}

fn run(scripts: &Scripts, step: Step, args: &[&str], cwd: &str, seconds: u64) -> Result<Ran> {
    let mut all = vec![script(scripts.tool_dir, step)?];
    all.extend(args.iter().map(|a| a.to_string()));
    let node = (scripts.node)()?;
    let done = scripts.programs.run(&Run { cwd: Some(cwd), timeout_ms: Some(seconds * 1000), ..Run::new(&node, &all) });
    if let Some(code) = &done.error {
        return Err(Error::new("error", format!("The {SKILL} skill's {} could not be run: spawnSync {node} {code}", step.script())));
    }
    let output = js_trim(&format!("{}{}", done.stdout, done.stderr)).to_string();
    Ok(Ran { ok: done.code == Some(0), code: done.code, output })
}

/// The last lines of a script's output, enough to say what went wrong.
fn tail(output: &str, lines: usize) -> String {
    let all: Vec<&str> = output.split('\n').collect();
    if all.len() > lines {
        let mut out = vec!["…"];
        out.extend(&all[all.len() - lines..]);
        out.join("\n")
    } else {
        all.join("\n")
    }
}

fn deck_name(name: &str) -> Result<()> {
    if !js_re!(r"(?i)\.html?$").is_match(name) {
        return Err(Error::usage(format!("A deck is an HTML file: \"{name}\" does not end in .html.")));
    }
    Ok(())
}

fn theme(given: Option<&str>) -> Result<&'static str> {
    DECK_THEMES.iter().copied().find(|t| Some(*t) == given).ok_or_else(|| Error::usage(format!("--theme is one of: {}.", DECK_THEMES.join(", "))))
}

/// A temporary folder of its own for the work, taken away when the work ends, whatever its end.
fn workdir<T>(work: impl FnOnce(&str) -> Result<T>) -> Result<T> {
    let base = std::env::temp_dir();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut n = 0u32;
    let dir = loop {
        let dir = base.join(format!("{}-deck-{}-{stamp}-{n}", brand::EXECUTABLE, std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&dir) {
            Ok(()) => break dir,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(error) => return Err(error.into()),
        }
    };
    let out = work(&dir.to_string_lossy());
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn with(value: impl serde::Serialize, more: Vec<(&str, Value)>) -> Result<Value> {
    let mut out = serde_json::to_value(value).map_err(|e| Error::internal(e.to_string()))?;
    if let Some(object) = out.as_object_mut() {
        for (key, value) in more {
            object.insert(key.to_string(), value);
        }
    }
    Ok(out)
}

/// Finishes a deck and saves it as a document of the node: the images its tokens name are embedded, the in-deck
/// menu is added, and the skill's strict check must pass; a deck that fails it is not saved, and the check's
/// words are the error.
pub fn build_deck(scripts: &Scripts, node: &TreeNode, name: &str, html: &str, given_theme: Option<&str>, overwrite: bool) -> Result<Value> {
    deck_name(name)?;
    let chosen = theme(given_theme)?;
    if js_trim(html).is_empty() {
        return Err(Error::usage("The deck is empty."));
    }
    workdir(|dir| {
        let file = join(dir, "deck.html");
        std::fs::write(&file, html)?;
        let mut steps = Vec::new();
        let plan: [(Step, &str, [&str; 3], &str); 3] = [
            (Step::Embed, "embed", [&file, "--theme", chosen], "Its images could not be embedded"),
            (Step::Menu, "menu", [&file, "--theme", chosen], "The in-deck menu could not be added"),
            (Step::Verify, "verify", [&file, "--strict", ""], "It does not pass the skill's check"),
        ];
        for (step, called, args, what) in plan {
            let args: Vec<&str> = args.into_iter().filter(|a| !a.is_empty()).collect();
            let ran = run(scripts, step, &args, dir, 120)?;
            if !ran.ok {
                return Err(Error::usage(format!("The deck was not saved. {what} ({}):\n{}", step.script(), tail(&ran.output, 40))));
            }
            steps.push(json!({ "step": called, "output": tail(&ran.output, 25) }));
        }
        with(put_document(node, name, &std::fs::read(&file)?, overwrite, None)?, vec![("theme", json!(chosen)), ("steps", Value::Array(steps))])
    })
}

/// A PDF or an editable PowerPoint file of a deck of the node, made by the skill's exporter, saved beside it.
pub fn export_deck(scripts: &Scripts, node: &TreeNode, name: &str, to: Option<&str>, overwrite: bool) -> Result<Value> {
    let (to, step) = match to {
        Some("pdf") => ("pdf", Step::Pdf),
        Some("pptx") => ("pptx", Step::Pptx),
        _ => return Err(Error::usage("--to is pdf or pptx.")),
    };
    let deck = find_document(node, name)?;
    deck_name(&deck.name)?;
    workdir(|dir| {
        let file = join(dir, "deck.html");
        std::fs::write(&file, std::fs::read(&deck.file)?)?;
        // The skill's rule: a deck that fails the check is never exported.
        let checked = run(scripts, Step::Verify, &[&file, "--strict"], dir, 120)?;
        if !checked.ok {
            return Err(Error::usage(format!("\"{}\" does not pass the skill's check, so it is not exported. Build it again (deck build):\n{}", deck.name, tail(&checked.output, 40))));
        }
        let out = join(dir, &format!("deck.{to}"));
        let ran = run(scripts, step, &[&file, "-o", &out], dir, 300)?;
        if ran.code == Some(NO_BROWSER) {
            return Err(Error::usage("The export needs Chrome, Chromium or Edge on this machine, and none was found."));
        }
        if !ran.ok || !exists(&out) {
            return Err(Error::usage(format!("\"{}\" could not be exported ({}):\n{}", deck.name, step.script(), tail(&ran.output, 40))));
        }
        let base = basename(&deck.name);
        let stem = &base[..base.len() - extname(base).len()];
        let saved = put_document(node, &format!("{stem}.{to}"), &std::fs::read(&out)?, overwrite, None)?;
        with(saved, vec![("from", json!(deck.name)), ("report", json!(tail(&ran.output, 25)))])
    })
}

/// A picture of a slide: its number and the file.
pub struct Shot {
    pub slide: u64,
    pub file: String,
}

/// The pictures of a deck's slides.
pub struct Shots {
    pub node: String,
    pub name: String,
    /// How many slides the deck has, when the script said it.
    pub slides: Option<u64>,
    pub shots: Vec<Shot>,
}

/// Pictures of a deck's slides as a browser shows them (1366 × 768), to look at before the deck is given: kept in
/// the tool's folder (`deck-shots/`, one set per deck, replaced each time), never beside the deck.
pub fn deck_shots(scripts: &Scripts, node: &TreeNode, name: &str, slides: &[usize]) -> Result<Shots> {
    let deck = find_document(node, name)?;
    deck_name(&deck.name)?;
    let out = join(&join(scripts.tool_dir, "deck-shots"), &sha1_hex(deck.file.as_bytes())[..16]);
    workdir(|dir| {
        let file = join(dir, "deck.html");
        std::fs::write(&file, std::fs::read(&deck.file)?)?;
        let shots = join(dir, "shots");
        let wanted = slides.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
        let mut args = vec![file.as_str(), "-o", &shots, "--viewports", "1366x768"];
        if !slides.is_empty() {
            args.extend(["--slides", wanted.as_str()]);
        }
        let ran = run(scripts, Step::Shots, &args, dir, 300)?;
        if ran.code == Some(NO_BROWSER) {
            return Err(Error::usage("Pictures of the slides need Chrome, Chromium or Edge on this machine, and none was found."));
        }
        let mut made = Vec::new();
        if exists(&shots) {
            for entry in std::fs::read_dir(&shots)? {
                let name = entry?.file_name().to_string_lossy().into_owned();
                if name.to_lowercase().ends_with(".png") {
                    made.push(name);
                }
            }
        }
        // The folder is read in the order of the names, so that two pictures of one slide always come the same way.
        crate::text::js_sort(&mut made);
        if !ran.ok || made.is_empty() {
            return Err(Error::usage(format!("No picture of \"{}\" could be made ({}):\n{}", deck.name, Step::Shots.script(), tail(&ran.output, 40))));
        }
        if exists(&out) {
            std::fs::remove_dir_all(&out)?;
        }
        crate::settings::private_dir(&out)?;
        let mut found: Vec<(u64, String)> = made.iter().map(|f| (js_re!(r"-s([0-9]+)-").captures(f).and_then(|m| m[1].parse().ok()).unwrap_or(0), join(&shots, f))).collect();
        found.sort_by_key(|(slide, _)| *slide);
        let mut rows = Vec::new();
        for (slide, from) in found {
            let to = join(&out, &format!("slide-{slide:02}.png"));
            std::fs::write(&to, std::fs::read(&from)?)?;
            rows.push(Shot { slide, file: to });
        }
        let total = js_re!(r"\(([0-9]+) slide\(s\)\)").captures(&ran.output).and_then(|m| m[1].parse().ok());
        Ok(Shots { node: node.path.clone(), name: deck.name.clone(), slides: total, shots: rows })
    })
}
