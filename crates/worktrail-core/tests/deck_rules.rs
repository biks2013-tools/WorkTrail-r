//! Rules of the deck commands, with the port that runs programs replaced by a fake that records every call:
//! only the six named scripts of the nbg-design skill are ever run, by the Node the settings name, on a copy of
//! the deck in a temporary folder, with arguments the tool builds; nothing the caller gives (a name, a theme, a
//! list of slides, a format) reaches a command line unless it is one of the fixed values; a deck that fails the
//! check is not saved; without the Node setting nothing runs and the error names it.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use worktrail_core::config::{Config, ConfigInputs};
use worktrail_core::ops::{Context, decks, documents, settings, tree};
use worktrail_core::ports::{Programs, Ran, Run};

const SCRIPTS: [&str; 6] = ["scripts/embed-assets.mjs", "scripts/add-deck-menu.mjs", "scripts/verify-deck.mjs", "scripts/export-pdf.mjs", "scripts/export-pptx.mjs", "scripts/screenshot-deck.mjs"];

/// A call: the program, its arguments, the folder it ran in.
type Call = (String, Vec<String>, Option<String>);

/// Stands in for Node: records what it was asked, and does what the skill's scripts would leave behind.
#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<Call>>,
    /// The check fails.
    failing: bool,
}

impl Programs for Fake {
    fn executable(&self, _: &str) -> bool {
        true
    }

    fn run(&self, run: &Run) -> Ran {
        self.calls.lock().unwrap().push((run.program.to_string(), run.args.to_vec(), run.cwd.map(str::to_string)));
        let script = Path::new(&run.args[0]).file_name().unwrap().to_string_lossy().into_owned();
        let out_of = || run.args.iter().position(|a| a == "-o").map(|at| run.args[at + 1].clone());
        match script.as_str() {
            "verify-deck.mjs" if self.failing => return Ran { code: Some(1), stdout: "RESULT: FAIL".into(), ..Default::default() },
            "export-pdf.mjs" | "export-pptx.mjs" => std::fs::write(out_of().unwrap(), "exported").unwrap(),
            "screenshot-deck.mjs" => {
                let dir = out_of().unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                for n in [2, 1] {
                    std::fs::write(Path::new(&dir).join(format!("deck-s{n:02}-1366x768.png")), format!("slide {n}")).unwrap();
                }
                return Ran { code: Some(0), stdout: "Done (2 slide(s))".into(), ..Default::default() };
            }
            _ => {}
        }
        Ran { code: Some(0), stdout: "ok".into(), ..Default::default() }
    }

    fn start(&self, _: &str, _: &[String], _: &str, _: u64) -> Option<Result<i32, String>> {
        panic!("a deck command never leaves a program running");
    }
}

struct Setup {
    base: PathBuf,
    config: Config,
}

impl Drop for Setup {
    /// The folders of a test are its own, made under the system's temporary folder: taken away when it ends.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn setup(name: &str, node: bool) -> Setup {
    let base = std::env::temp_dir().join(format!("worktrail-decks-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for sub in ["home", "cwd", "skill/scripts"] {
        std::fs::create_dir_all(base.join(sub)).unwrap();
    }
    let base = base.canonicalize().unwrap();
    let at = |sub: &str| base.join(sub).to_string_lossy().into_owned();
    std::fs::write(base.join("skill/SKILL.md"), "---\nname: nbg-design\n---\nDecks.").unwrap();
    for script in SCRIPTS {
        std::fs::write(base.join("skill").join(script), "// a stand-in").unwrap();
    }
    // A script of the skill that is not one of the six: it must never be run.
    std::fs::write(base.join("skill/scripts/export-gslides.mjs"), "// not on the list").unwrap();
    let mut env = vec![("WORKTRAIL_ROOT".to_string(), at("root"))];
    if node {
        env.push(("WORKTRAIL_APP_NODE".to_string(), "/the/node".to_string()));
    }
    let config = Config::new(ConfigInputs { home_dir: at("home"), cwd: at("cwd"), env, ..Default::default() }).unwrap();
    Setup { base, config }
}

fn started<'a>(s: &'a Setup, fake: &'a Fake) -> Context<'a> {
    let cx = Context::system(&s.config).with_programs(fake, None);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "topic", None, &[]).unwrap();
    settings::skill_add(&cx, &s.base.join("skill").to_string_lossy(), Some("nbg-design")).unwrap();
    cx
}

const HTML: &str = "<html><body><section>One</section></body></html>";

#[test]
fn only_the_named_scripts_run_by_the_named_node_on_a_copy_with_the_tool_s_arguments() {
    let s = setup("named", true);
    let fake = Fake::default();
    let cx = started(&s, &fake);
    decks::deck_build(&cx, "Case", "deck.html", || Ok(HTML.to_string()), Some("nbg"), false).unwrap();
    decks::deck_export(&cx, "Case", "deck.html", Some("pdf"), false).unwrap();
    decks::deck_export(&cx, "Case", "deck.html", Some("pptx"), false).unwrap();
    let shots = decks::deck_shots(&cx, "Case", "deck.html", Some("2,1"), false, None, false).unwrap();
    assert_eq!(shots["slides"], 2);
    assert_eq!(shots["shots"].as_array().unwrap().iter().map(|s| s["slide"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2]);
    assert!(shots["shots"][0]["file"].as_str().unwrap().starts_with(&format!("{}/deck-shots/", s.config.tool_dir)));

    let skill = s.base.join("skill").to_string_lossy().into_owned();
    let case = s.base.join("root/Case").to_string_lossy().into_owned();
    let calls = fake.calls.lock().unwrap();
    let ran: Vec<&str> = calls.iter().map(|(_, args, _)| args[0].strip_prefix(&format!("{skill}/")).expect("a script of the skill")).collect();
    assert_eq!(ran, ["scripts/embed-assets.mjs", "scripts/add-deck-menu.mjs", "scripts/verify-deck.mjs", "scripts/verify-deck.mjs", "scripts/export-pdf.mjs", "scripts/verify-deck.mjs", "scripts/export-pptx.mjs", "scripts/screenshot-deck.mjs"]);
    for (program, args, cwd) in calls.iter() {
        assert_eq!(program, "/the/node");
        let cwd = cwd.as_deref().expect("run in the temporary folder");
        assert!(!cwd.starts_with(&case) && !Path::new(cwd).exists(), "the copy is outside the node and gone afterwards: {cwd}");
        assert_eq!(args[1], format!("{cwd}/deck.html"), "the script works on the copy");
        // Every other argument is a word of the tool, a fixed value, or a path inside the temporary folder.
        for arg in &args[2..] {
            assert!(["--theme", "nbg", "--strict", "-o", "--viewports", "1366x768", "--slides", "2,1"].contains(&arg.as_str()) || arg.starts_with(&format!("{cwd}/")), "{arg}");
        }
    }
}

#[test]
fn what_the_caller_gives_never_reaches_a_command_line_unless_it_is_a_fixed_value() {
    let s = setup("given", true);
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let build = |name: &str, theme: Option<&str>| decks::deck_build(&cx, "Case", name, || Ok(HTML.to_string()), theme, false);
    assert_eq!(build("deck.html", Some("nbg --allow-all")).unwrap_err().kind, "usage");
    assert_eq!(build("deck.html", Some("../other")).unwrap_err().kind, "usage");
    assert_eq!(build("deck.html", None).unwrap_err().kind, "usage");
    assert_eq!(build("deck.mjs", Some("nbg")).unwrap_err().kind, "usage");
    assert_eq!(decks::deck_build(&cx, "Case", "deck.html", || Ok("  \n".to_string()), Some("nbg"), false).unwrap_err().kind, "usage");
    assert!(fake.calls.lock().unwrap().is_empty(), "nothing ran for what was refused");

    build("deck.html", Some("aihub")).unwrap();
    let before = fake.calls.lock().unwrap().len();
    for to in [Some("gslides"), Some("pdf --upload"), Some("../../x"), None] {
        assert_eq!(decks::deck_export(&cx, "Case", "deck.html", to, false).unwrap_err().kind, "usage");
    }
    for slides in ["1;rm", "--config=x", "1,x", "0"] {
        assert_eq!(decks::deck_shots(&cx, "Case", "deck.html", Some(slides), false, None, false).unwrap_err().kind, "usage", "{slides}");
    }
    // A document that is no deck is not given to a script.
    documents::doc_write(&cx, "Case", "notes.md", documents::TextSource::Text(&|| Ok("# Notes".to_string())), false, None).unwrap();
    assert_eq!(decks::deck_export(&cx, "Case", "notes.md", Some("pdf"), false).unwrap_err().kind, "usage");
    assert_eq!(decks::deck_shots(&cx, "Case", "notes.md", None, false, None, false).unwrap_err().kind, "usage");
    assert_eq!(fake.calls.lock().unwrap().len(), before, "nothing ran for what was refused");
}

#[test]
fn a_deck_that_fails_the_check_is_not_saved_or_exported() {
    let s = setup("failing", true);
    let fake = Fake { failing: true, ..Default::default() };
    let cx = started(&s, &fake);
    let error = decks::deck_build(&cx, "Case", "deck.html", || Ok(HTML.to_string()), Some("nbg"), false).unwrap_err();
    assert!(error.message.starts_with("The deck was not saved. It does not pass the skill's check (scripts/verify-deck.mjs):\nRESULT: FAIL"), "{}", error.message);
    assert!(!s.base.join("root/Case/_documents/deck.html").exists());
    // A deck that is there (written as a plain document) is checked before it is exported, and refused.
    documents::doc_write(&cx, "Case", "plain.html", documents::TextSource::Text(&|| Ok(HTML.to_string())), false, None).unwrap();
    let error = decks::deck_export(&cx, "Case", "plain.html", Some("pdf"), false).unwrap_err();
    assert!(error.message.contains("does not pass the skill's check, so it is not exported"), "{}", error.message);
    let calls = fake.calls.lock().unwrap();
    assert!(calls.iter().all(|(_, args, _)| !args[0].contains("export-")), "no exporter ran");
    assert!(!s.base.join("root/Case/_documents/plain.pdf").exists());
}

#[test]
fn without_the_node_setting_nothing_runs_and_the_error_names_it() {
    let s = setup("no-node", false);
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let error = decks::deck_build(&cx, "Case", "deck.html", || Ok(HTML.to_string()), Some("nbg"), false).unwrap_err();
    assert_eq!(error.kind, "config");
    assert!(error.message.contains("WORKTRAIL_APP_NODE is not set"), "{}", error.message);
    assert!(fake.calls.lock().unwrap().is_empty());
    assert!(!s.base.join("root/Case/_documents/deck.html").exists());
}

#[test]
fn a_skill_whose_script_leads_out_of_it_is_refused() {
    let s = setup("outside", true);
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let script = s.base.join("skill/scripts/embed-assets.mjs");
    std::fs::remove_file(&script).unwrap();
    std::fs::write(s.base.join("elsewhere.mjs"), "// outside the skill").unwrap();
    std::os::unix::fs::symlink(s.base.join("elsewhere.mjs"), &script).unwrap();
    let error = decks::deck_build(&cx, "Case", "deck.html", || Ok(HTML.to_string()), Some("nbg"), false).unwrap_err();
    assert!(error.message.contains("has no scripts/embed-assets.mjs"), "{}", error.message);
    assert!(fake.calls.lock().unwrap().is_empty());
}
