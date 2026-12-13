//! Port of app/Sources/WorktreeKit/PromptHistory.swift

/// The prompts sent to the assistant, walked with ↑ and ↓ in its input as in a shell:
/// ↑ goes to older prompts, ↓ to newer ones and finally back to what was being written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptHistory {
    /// Oldest first.
    entries: Vec<String>,
    limit: usize,
    /// The entry shown now; `None` while the user's own text is shown.
    position: Option<usize>,
    /// What was in the input before the first ↑.
    unsent: String,
}

impl Default for PromptHistory {
    fn default() -> Self {
        PromptHistory::new(Vec::new(), 200)
    }
}

impl PromptHistory {
    /// The Swift's defaults are no entries and a limit of 200 (`PromptHistory::default()`).
    pub fn new(entries: Vec<String>, limit: usize) -> Self {
        let skip = entries.len().saturating_sub(limit);
        PromptHistory { entries: entries.into_iter().skip(skip).collect(), limit, position: None, unsent: String::new() }
    }

    /// Oldest first.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The entry shown now; `None` while the user's own text is shown.
    pub fn position(&self) -> Option<usize> {
        self.position
    }

    /// A sent prompt; the same prompt twice in a row is kept once.
    pub fn add(&mut self, text: &str) {
        // `trimmingCharacters(in: .whitespacesAndNewlines)`: Foundation's set is Unicode's White_Space and U+200B.
        let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{200B}');
        self.position = None;
        self.unsent.clear();
        if text.is_empty() {
            return;
        }
        if self.entries.last().map(String::as_str) != Some(text) {
            self.entries.push(text.to_string());
        }
        if self.entries.len() > self.limit {
            let extra = self.entries.len() - self.limit;
            self.entries.drain(..extra);
        }
    }

    /// The older prompt, or `None` when there is none (the input stays as it is).
    pub fn previous(&mut self, current: &str) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        let at = match self.position {
            Some(at) => {
                if at == 0 {
                    return None;
                }
                at - 1
            }
            None => {
                self.unsent = current.to_string();
                self.entries.len() - 1
            }
        };
        self.position = Some(at);
        Some(self.entries[at].clone())
    }

    /// The newer prompt, or what was being written after the newest; `None` when not walking.
    // The Swift's name; not an `Iterator`: `None` does not end anything, and `previous` walks the other way.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<String> {
        let at = self.position?;
        if at + 1 < self.entries.len() {
            self.position = Some(at + 1);
            return Some(self.entries[at + 1].clone());
        }
        self.position = None;
        Some(self.unsent.clone())
    }
}
