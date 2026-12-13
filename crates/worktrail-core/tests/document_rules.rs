//! Rules of the commands that make and read documents, with the machine's programs replaced by fakes that count
//! what they are asked: nothing is written beside a file, a set of pictures is saved whole or not at all and
//! never over a file of the folder, an empty document never replaces one, a file outside the tree is not
//! rendered, and what was drawn once is not drawn again.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use worktrail_core::config::{Config, ConfigInputs};
use worktrail_core::ops::{Context, documents, files, tree};
use worktrail_core::ports::{Pdf, Renderer, Svg, ToolFailure};

#[derive(Default)]
struct Fake {
    /// The pages each call of `draw` was asked for.
    drawn: Mutex<Vec<Vec<usize>>>,
    rendered: Mutex<Vec<String>>,
    read: Mutex<usize>,
}

impl Svg for Fake {
    fn available(&self) -> bool {
        false
    }

    fn draw(&self, _: &str, _: u32) -> Result<Option<Vec<u8>>, ToolFailure> {
        Err(ToolFailure::NotFound)
    }
}

impl Renderer for Fake {
    fn to_pdf(&self, _: &str, _: &str, out_dir: &str, file: &str) -> Result<(), ToolFailure> {
        self.rendered.lock().unwrap().push(file.to_string());
        std::fs::write(Path::new(out_dir).join("made.pdf"), "a PDF").map_err(|e| ToolFailure::Failed(e.to_string()))
    }
}

impl Pdf for Fake {
    /// Every file has five pages.
    fn draw(&self, _: &str, dir: &str, pages: &[usize], _: u32) -> Result<usize, ToolFailure> {
        self.drawn.lock().unwrap().push(pages.to_vec());
        for n in pages.iter().filter(|n| **n <= 5) {
            std::fs::write(Path::new(dir).join(format!("page-{n:03}.png")), format!("picture {n}")).unwrap();
        }
        Ok(5)
    }

    fn texts(&self, pdfs: &[String], _: &str) -> Option<Vec<Option<Vec<String>>>> {
        *self.read.lock().unwrap() += 1;
        let page = |n: usize, word: &str| format!("Page {n}\n{}", format!("{word} words that fill the page so that it has text enough to compare. ").repeat(3));
        Some(pdfs.iter().map(|file| Some(if file.ends_with("b.pdf") { vec![page(1, "same"), page(2, "other")] } else { vec![page(1, "same"), page(2, "first")] })).collect())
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

fn setup(name: &str) -> Setup {
    let base = std::env::temp_dir().join(format!("worktrail-documents-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for sub in ["home", "cwd"] {
        std::fs::create_dir_all(base.join(sub)).unwrap();
    }
    let base = base.canonicalize().unwrap();
    let at = |sub: &str| base.join(sub).to_string_lossy().into_owned();
    let env = [("WORKTRAIL_ROOT".to_string(), at("root")), ("WORKTRAIL_SOFFICE_COMMAND".to_string(), "soffice".to_string())].to_vec();
    let config = Config::new(ConfigInputs { home_dir: at("home"), cwd: at("cwd"), env, ..Default::default() }).unwrap();
    Setup { base, config }
}

/// Every file under a folder, from it.
fn files_under(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, from: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap()) {
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), from, out);
            } else {
                out.push(entry.path().strip_prefix(from).unwrap().to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn started<'a>(s: &'a Setup, fake: &'a Fake) -> Context<'a> {
    let cx = Context::system(&s.config).with_machine(fake, fake, fake);
    tree::init(&cx).unwrap();
    tree::node_add(&cx, "/", "Case", "topic", None, &[]).unwrap();
    cx
}

#[test]
fn pictures_of_pages_are_kept_in_the_tool_s_folder_and_drawn_once() {
    let s = setup("pictures");
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let case = s.base.join("root/Case");
    std::fs::write(case.join("a.pdf"), "a PDF").unwrap();
    let before = files_under(&case);

    let made = files::file_pictures(&cx, "Case", "a.pdf", Some("2,4"), false, None, false).unwrap();
    assert_eq!(made["count"], 5);
    assert_eq!(*fake.drawn.lock().unwrap(), vec![vec![1], vec![2, 4]]);
    assert_eq!(files_under(&case), before, "something was written in the node");
    let picture = made["pictures"][0]["file"].as_str().unwrap();
    assert!(picture.starts_with(&s.config.tool_dir) && picture.ends_with("page-002.png"), "{picture}");

    // Asked again with one page more: the first page is drawn to count the pages, then only the one missing.
    files::file_pictures(&cx, "Case", "a.pdf", Some("2-4"), false, None, false).unwrap();
    assert_eq!(fake.drawn.lock().unwrap()[2..], [vec![1], vec![3]]);

    // A page that is not there is refused before anything is saved.
    let refused = files::file_pictures(&cx, "Case", "a.pdf", Some("5-6"), true, None, false).unwrap_err();
    assert_eq!((refused.kind.as_str(), refused.message.as_str()), ("usage", "\"a.pdf\" has 5 page(s); there is no 6."));
    assert_eq!(files_under(&case), before);
}

#[test]
fn a_set_of_pictures_is_saved_whole_or_not_at_all() {
    let s = setup("save");
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let case = s.base.join("root/Case");
    std::fs::write(case.join("a.pdf"), "a PDF").unwrap();
    // A file of the node's own folder, shown as a document, has the name the second picture would get.
    std::fs::write(case.join("a - page 02.png"), "the user's own").unwrap();
    files::file_mark(&cx, "Case", &["a - page 02.png".to_string()], Some("document")).unwrap();

    for overwrite in [false, true] {
        let refused = files::file_pictures(&cx, "Case", "a.pdf", Some("1-3"), true, None, overwrite).unwrap_err();
        assert_eq!(refused.kind, "conflict");
        assert!(refused.message.ends_with("A file of the folder or an attachment is never replaced."), "{}", refused.message);
        assert!(!case.join("_documents").join("a - page 01.png").exists(), "the first picture was saved though the set was refused");
        assert_eq!(std::fs::read_to_string(case.join("a - page 02.png")).unwrap(), "the user's own");
    }

    // In a working folder: a name that is taken stops the whole set too.
    files::file_pictures(&cx, "Case", "a.pdf", Some("2"), false, Some("look"), false).unwrap();
    let refused = files::file_pictures(&cx, "Case", "a.pdf", Some("1-2"), false, Some("look"), false).unwrap_err();
    assert_eq!(refused.kind, "conflict");
    assert!(!case.join("_work/look/a - page 01.png").exists());
    let both = files::file_pictures(&cx, "Case", "a.pdf", Some("1"), true, Some("look"), false).unwrap_err();
    assert_eq!(both.message, "--save and --work: one or the other");
}

#[test]
fn a_file_is_rendered_only_inside_the_tree_and_only_once() {
    let s = setup("render");
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let case = s.base.join("root/Case");
    let inside = case.join("offer.docx").to_string_lossy().into_owned();
    std::fs::write(&inside, "a Word file").unwrap();
    let outside = s.base.join("outside.docx").to_string_lossy().into_owned();
    std::fs::write(&outside, "a Word file").unwrap();

    let refused = files::file_render(&cx, &outside).unwrap_err();
    assert_eq!((refused.kind.as_str(), refused.message), ("usage", format!("\"{outside}\" is not a file of the tree.")));
    let sneaky = format!("{}/../../outside.docx", case.to_string_lossy());
    assert_eq!(files::file_render(&cx, &sneaky).unwrap_err().kind, "usage");
    assert!(fake.rendered.lock().unwrap().is_empty(), "LibreOffice was asked for a file outside the tree");

    let first = files::file_render(&cx, &inside).unwrap();
    let again = files::file_render(&cx, &inside).unwrap();
    assert_eq!((first["cached"].as_bool(), again["cached"].as_bool()), (Some(false), Some(true)));
    assert_eq!(first["pdf"], again["pdf"]);
    assert!(first["pdf"].as_str().unwrap().starts_with(&s.config.tool_dir));
    assert_eq!(fake.rendered.lock().unwrap().len(), 1);
    assert_eq!(files_under(&case), vec!["node.json".to_string(), "offer.docx".to_string()], "something was written beside the file");
    // The working folder of the making is gone.
    let left: Vec<String> = files_under(&Path::new(&s.config.tool_dir).join("renditions"));
    assert_eq!(left.len(), 1, "{left:?}");

    // A changed file is made again.
    std::fs::write(&inside, "a longer Word file").unwrap();
    assert_eq!(files::file_render(&cx, &inside).unwrap()["cached"], false);
}

#[test]
fn an_empty_document_never_replaces_one_and_a_made_one_only_when_told() {
    let s = setup("new");
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let file = s.base.join("root/Case/_documents/Offer.docx");
    let text = documents::TextSource::Text(&|| Ok("# Offer\n\nThe first text.\n".to_string()));
    documents::doc_make(&cx, "Case", "Offer.docx", text, false, None).unwrap();
    let made = std::fs::read(&file).unwrap();

    let refused = documents::doc_new(&cx, "Case", "offer.DOCX", None).unwrap_err();
    assert_eq!((refused.kind.as_str(), refused.message.as_str()), ("conflict", "\"Case\" already has a document \"Offer.docx\". Choose another name."));
    let other = documents::TextSource::Text(&|| Ok("Another text.".to_string()));
    assert_eq!(documents::doc_make(&cx, "Case", "Offer.docx", other, false, None).unwrap_err().kind, "conflict");
    assert_eq!(std::fs::read(&file).unwrap(), made, "the document was replaced");

    // Without a drawer of SVG pictures the document is refused, and nothing is left of it.
    std::fs::write(s.base.join("root/Case/flow.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"/>").unwrap();
    let with_svg = documents::TextSource::Text(&|| Ok("![flow](flow.svg)\n".to_string()));
    let refused = documents::doc_make(&cx, "Case", "Flow.docx", with_svg, false, None).unwrap_err();
    assert!(refused.kind == "usage" && refused.message.starts_with("An SVG picture is drawn"), "{}", refused.message);
    assert!(!s.base.join("root/Case/_documents/Flow.docx").exists());
}

#[test]
fn the_text_of_a_pdf_is_read_once_and_kept_in_the_tool_s_folder() {
    let s = setup("text");
    let fake = Fake::default();
    let cx = started(&s, &fake);
    let case = s.base.join("root/Case");
    for name in ["a.pdf", "b.pdf"] {
        std::fs::write(case.join(name), "a PDF").unwrap();
    }
    files::file_mark(&cx, "Case", &["a.pdf".to_string(), "b.pdf".to_string()], Some("document")).unwrap();
    let before = files_under(&case);
    let asked = documents::ChangesAsked { against: Some("a.pdf"), pages: Some("1-2"), ..Default::default() };
    let first = documents::doc_version_changes(&cx, "Case", "b.pdf", &asked).unwrap();
    assert_eq!((first["same"].as_u64(), first["changed"].as_u64(), first["pages"][1]["was"].as_u64()), (Some(1), Some(1), Some(2)));
    assert_eq!(*fake.read.lock().unwrap(), 2);
    let again = documents::doc_version_changes(&cx, "Case", "b.pdf", &asked).unwrap();
    assert_eq!(first, again);
    assert_eq!(*fake.read.lock().unwrap(), 2, "the PDFs were read again though their text was kept");
    assert_eq!(files_under(&case), before, "something was written in the node");
    // No picture is drawn unless asked for.
    assert!(fake.drawn.lock().unwrap().is_empty());
}
