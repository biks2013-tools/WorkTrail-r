//! The ports `Svg`, `Renderer` and `Pdf` on a real machine, by the programs upstream uses: macOS's Quick Look
//! (`qlmanage`) draws an SVG, LibreOffice (`soffice`) makes a PDF of an Office file, and macOS's PDFKit, reached
//! through JavaScript for Automation (`osascript`), draws and reads the pages of a PDF. Nothing to install but
//! LibreOffice. The two scripts are upstream's (src/pagePictures.ts, src/pageText.ts), unchanged, so that the
//! pictures and the text of a page are what upstream gets. On another system the first and the third say they
//! are not there.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use worktrail_core::ports::{Pdf, Renderer, Svg, ToolFailure};

const QUICK_LOOK: &str = "/usr/bin/qlmanage";
const OSASCRIPT: &str = "/usr/bin/osascript";

/// Upstream's script for covers and pages as JPEG (src/workstreamPage.ts), taken by test_scripts/extract-page-templates.mjs.
/// Arguments: the width, then triples: a PDF, the number of a page (from 1), the JPEG to write of it.
const COVERS: &str = include_str!("covers.jxa");

/// Arguments: the PDF, the folder, the pages ("2,4"), the width. Answers
/// `{"pages": n, "made": [{"page", "file", "width", "height"}]}`; a page that is not there is skipped.
const DRAW: &str = r#"ObjC.import("Quartz"); ObjC.import("AppKit");
function run(argv) {
  const [pdf, out, wanted, wide] = argv;
  const doc = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(pdf));
  if (doc.isNil()) throw new Error("the file could not be opened as a PDF");
  const count = doc.pageCount;
  const made = [];
  for (const n of wanted.split(",").map(Number)) {
    if (!(n >= 1 && n <= count)) continue;
    const page = doc.pageAtIndex(n - 1);
    const box = page.boundsForBox($.kPDFDisplayBoxCropBox);
    const scale = Number(wide) / box.size.width;
    const w = Math.round(box.size.width * scale), h = Math.round(box.size.height * scale);
    const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(null, w, h, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0);
    const context = $.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep);
    $.NSGraphicsContext.saveGraphicsState;
    $.NSGraphicsContext.setCurrentContext(context);
    $.NSColor.whiteColor.setFill;
    $.NSRectFill($.NSMakeRect(0, 0, w, h));
    $.CGContextScaleCTM(context.CGContext, scale, scale);
    page.drawWithBoxToContext($.kPDFDisplayBoxCropBox, context.CGContext);
    $.NSGraphicsContext.restoreGraphicsState;
    const file = out + "/page-" + String(n).padStart(3, "0") + ".png";
    if (!rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $()).writeToFileAtomically(file, true)) throw new Error("could not write " + file);
    made.push({ page: n, file, width: w, height: h });
  }
  return JSON.stringify({ pages: Number(count), made });
}"#;

/// Arguments: the file to write, then the PDFs. Writes `[[page, page…] | null, …]`, one entry for each PDF.
const TEXT: &str = r#"ObjC.import("Quartz"); ObjC.import("Foundation");
function run(argv) {
  const out = argv[0], all = [];
  for (const pdf of argv.slice(1)) {
    const doc = $.PDFDocument.alloc.initWithURL($.NSURL.fileURLWithPath(pdf));
    if (doc.isNil()) { all.push(null); continue; }
    const pages = [];
    for (let n = 0; n < doc.pageCount; n++) {
      const text = doc.pageAtIndex(n).string;
      pages.push(text.isNil() ? "" : ObjC.unwrap(text));
    }
    all.push(pages);
  }
  $.NSString.alloc.initWithUTF8String(JSON.stringify(all)).writeToFileAtomicallyEncodingError(out, true, $.NSUTF8StringEncoding, null);
  return String(all.length);
}"#;

struct Ran {
    stdout: String,
}

/// Runs a program and waits for it at most `limit`; past that it is stopped. A program that ends with another
/// code than 0 failed: what it wrote as its error, or that code.
fn run(program: &str, args: &[&str], limit: Duration, quiet: bool) -> Result<Ran, ToolFailure> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    if quiet {
        command.stdout(Stdio::null()).stderr(Stdio::null());
    } else {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(ToolFailure::NotFound),
        Err(error) => return Err(ToolFailure::Failed(error.to_string())),
    };
    // What it writes is read beside the waiting, so that a full pipe never holds it.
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
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ToolFailure::TimedOut);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(error) => return Err(ToolFailure::Failed(error.to_string())),
        }
    };
    let (stdout, stderr) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if !status.success() {
        let said = stderr.trim();
        return Err(ToolFailure::Failed(if said.is_empty() { format!("{program} ended with {status}") } else { said.to_string() }));
    }
    Ok(Ran { stdout })
}

/// The machine's own programs.
pub struct Machine;

impl Svg for Machine {
    fn available(&self) -> bool {
        cfg!(target_os = "macos") && std::path::Path::new(QUICK_LOOK).exists()
    }

    fn draw(&self, file: &str, side: u32) -> Result<Option<Vec<u8>>, ToolFailure> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let out = std::env::temp_dir().join(format!("worktrail-svg-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&out).map_err(|error| ToolFailure::Failed(error.to_string()))?;
        let ran = run(QUICK_LOOK, &["-t", "-s", &side.to_string(), "-o", &out.to_string_lossy(), file], Duration::from_secs(60), true);
        let name = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let drawn = std::fs::read(out.join(format!("{name}.png"))).ok();
        let _ = std::fs::remove_dir_all(&out);
        ran.map(|_| drawn)
    }
}

impl Renderer for Machine {
    fn to_pdf(&self, soffice: &str, profile: &str, out_dir: &str, file: &str) -> Result<(), ToolFailure> {
        run(soffice, &[&format!("-env:UserInstallation=file://{profile}"), "--headless", "--norestore", "--convert-to", "pdf", "--outdir", out_dir, file], Duration::from_secs(180), false).map(|_| ())
    }
}

impl Pdf for Machine {
    fn draw(&self, pdf: &str, dir: &str, pages: &[usize], width: u32) -> Result<usize, ToolFailure> {
        let wanted = pages.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
        let ran = run(OSASCRIPT, &["-l", "JavaScript", "-e", DRAW, pdf, dir, &wanted, &width.to_string()], Duration::from_secs(300), false)?;
        // `{"pages": n, …}`: only the number is needed here; the pictures are looked for where they were to be made.
        let count = ran.stdout.split("\"pages\":").nth(1).map(|rest| rest.chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).and_then(|digits| digits.parse().ok());
        count.ok_or_else(|| ToolFailure::Failed(format!("osascript answered what is not understood: {}", ran.stdout.trim())))
    }

    fn covers(&self, width: u32, triples: &[String]) -> Result<(), ToolFailure> {
        let width = width.to_string();
        let mut args = vec!["-l", "JavaScript", "-e", COVERS, width.as_str()];
        args.extend(triples.iter().map(String::as_str));
        run(OSASCRIPT, &args, Duration::from_secs(300), false).map(|_| ())
    }

    fn texts(&self, pdfs: &[String], scratch: &str) -> Option<Vec<Option<Vec<String>>>> {
        let mut args = vec!["-l", "JavaScript", "-e", TEXT, scratch];
        args.extend(pdfs.iter().map(String::as_str));
        let ran = run(OSASCRIPT, &args, Duration::from_secs(300), false);
        let read = std::fs::read(scratch).ok().and_then(|bytes| worktrail_core::ports::pages_from_json(&String::from_utf8_lossy(&bytes)));
        let _ = std::fs::remove_file(scratch);
        ran.ok().and(read)
    }
}
