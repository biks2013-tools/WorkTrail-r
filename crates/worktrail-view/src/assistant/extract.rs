//! Port of app/Sources/WorktreeKit/Assistant.swift: `DocumentExtractor`.
//!
//! Only the decision is ported: which files are read and by which means, how the pages of a PDF are put
//! together, and the wording of the refusals. The reading itself (PDFKit's `PDFDocument`, AppKit's
//! `NSAttributedString` for `.doc` and `.rtf`) is the caller's, through [`DocumentReader`].

use std::fmt;

/// An error with a kind and a message (`CLIError` of WorktreeCLI.swift).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliError {
    pub kind: String,
    pub message: String,
}

impl CliError {
    pub fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        CliError {
            kind: kind.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CliError {}

/// What opening a PDF gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfOpening {
    /// It could not be opened (no file, not a PDF).
    CannotOpen,
    /// It is protected with a password.
    Locked,
    /// The text of each page, in order ("" for a page without text).
    Pages(Vec<String>),
}

/// The means of reading that the app has (PDFKit and AppKit in the Swift).
pub trait DocumentReader {
    fn pdf(&self, path: &str) -> PdfOpening;
    /// The text of an old Word (.doc) or rich text (.rtf) file; the error is the reader's own message.
    fn rich_text(&self, path: &str) -> Result<String, String>;
}

/// Why a document was not read: refused here (`CLIError` in the Swift), or the reader's failure, passed on as
/// it came (the Swift lets `NSAttributedString`'s error through).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtractError {
    Refused(CliError),
    Reader(String),
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExtractError::Refused(error) => f.write_str(&error.message),
            ExtractError::Reader(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ExtractError {}

/// `URL.pathExtension`: what follows the last dot of the last part of the path, when the dot is not its first
/// character and something follows it.
pub fn path_extension(path: &str) -> &str {
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    match name.rfind('.') {
        Some(index) if index > 0 && index + 1 < name.len() => &name[index + 1..],
        _ => "",
    }
}

/// Reads for the agent the documents its own process cannot: PDF, old Word, rich text.
pub fn extract(path: &str, reader: &impl DocumentReader) -> Result<String, ExtractError> {
    let extension = path_extension(path);
    match extension.to_lowercase().as_str() {
        "pdf" => match reader.pdf(path) {
            PdfOpening::CannotOpen => Err(ExtractError::Refused(CliError::new(
                "extract",
                "the PDF cannot be opened",
            ))),
            PdfOpening::Locked => Err(ExtractError::Refused(CliError::new(
                "extract",
                "the PDF is protected with a password",
            ))),
            PdfOpening::Pages(pages) => Ok(pages
                .iter()
                .enumerate()
                .filter(|(_, text)| !text.trim().is_empty())
                .map(|(index, text)| format!("[page {}]\n{text}", index + 1))
                .collect::<Vec<_>>()
                .join("\n\n")),
        },
        "doc" | "rtf" => reader.rich_text(path).map_err(ExtractError::Reader),
        _ => Err(ExtractError::Refused(CliError::new(
            "extract",
            format!("files of type .{extension} cannot be read"),
        ))),
    }
}
