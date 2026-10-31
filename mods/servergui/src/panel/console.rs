//! The console: the server's log as it happens, and a line to type into.

use std::collections::BTreeSet;

use primitive_server::admin::{Kind, Level, LogLine};

use crate::source::Source;

/// How many lines the window keeps: the server's own ring (`admin::LOG_LINES`).
pub const KEPT: usize = primitive_server::admin::LOG_LINES;

/// How many typed lines Up and Down walk back through.
pub const HISTORY: usize = 200;

pub struct Console {
    pub lines: Vec<LogLine>,
    cursor: u64,
    /// Lines the server's ring dropped before the window read them --
    /// counted and said, never silently missing.
    pub missed: u64,
    /// The kinds shown; a kind not in here is filtered out.
    pub shown: BTreeSet<Kind>,
    /// The least a line must be to be shown.
    pub min_level: Level,
    /// Shown only if they contain this, without case.
    pub search: String,
    /// The line being typed.
    pub input: String,
    history: Vec<String>,
    /// Where Up has walked to in `history`, or `None` at the line being
    /// typed (which is kept in `draft` while walking).
    walking: Option<usize>,
    draft: String,
    completion: Option<Completion>,
    /// Keep the view at the newest line.
    pub follow: bool,
}

/// A Tab press's state, so the next press offers the next match.
#[derive(Clone, Debug)]
struct Completion {
    /// The line before the word being completed.
    head: String,
    /// Every match, in order.
    options: Vec<String>,
    at: usize,
    /// What the line was made into, to tell a second Tab from a new word.
    produced: String,
}

impl Default for Console {
    fn default() -> Self {
        Console {
            lines: Vec::new(),
            cursor: 0,
            missed: 0,
            shown: Kind::ALL.into_iter().collect(),
            min_level: Level::Info,
            search: String::new(),
            input: String::new(),
            history: Vec::new(),
            walking: None,
            draft: String::new(),
            completion: None,
            follow: true,
        }
    }
}

impl Console {
    /// Reads every line since the last read.
    pub fn pull(&mut self, src: &dyn Source) {
        let new = src.log_since(self.cursor);
        if let Some(first) = new.first() {
            self.missed += first.seq.saturating_sub(self.cursor);
        }
        if let Some(last) = new.last() {
            self.cursor = last.seq + 1;
        }
        self.lines.extend(new);
        if self.lines.len() > KEPT {
            let extra = self.lines.len() - KEPT;
            self.lines.drain(..extra);
        }
    }

    /// Whether a line passes the filters and the search.
    pub fn passes(&self, line: &LogLine) -> bool {
        if !self.shown.contains(&line.kind) || line.level < self.min_level {
            return false;
        }
        let search = self.search.trim();
        search.is_empty() || line.text.to_lowercase().contains(&search.to_lowercase())
    }

    /// The lines the filters and the search let through, oldest first.
    pub fn visible(&self) -> Vec<&LogLine> {
        self.lines.iter().filter(|l| self.passes(l)).collect()
    }

    pub fn toggle_kind(&mut self, kind: Kind) {
        if !self.shown.remove(&kind) {
            self.shown.insert(kind);
        }
    }

    /// Enter: the typed line goes to the server and into the history.
    /// `None` for an empty line, which sends nothing.
    pub fn submit(&mut self, src: &dyn Source) -> Option<String> {
        let line = self.input.trim().to_string();
        self.input.clear();
        self.walking = None;
        self.completion = None;
        if line.is_empty() {
            return None;
        }
        // The same line twice running is one entry, as a shell keeps it.
        if self.history.last() != Some(&line) {
            self.history.push(line.clone());
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
        src.submit(&line);
        Some(line)
    }

    /// Up: one line further back.
    pub fn history_back(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let at = match self.walking {
            None => {
                self.draft = self.input.clone();
                self.history.len() - 1
            }
            Some(0) => 0,
            Some(at) => at - 1,
        };
        self.walking = Some(at);
        self.input = self.history[at].clone();
        self.completion = None;
    }

    /// Down: one line forward, and past the newest, the line that was
    /// being typed before Up was pressed.
    pub fn history_forward(&mut self) {
        let Some(at) = self.walking else { return };
        if at + 1 < self.history.len() {
            self.walking = Some(at + 1);
            self.input = self.history[at + 1].clone();
        } else {
            self.walking = None;
            self.input = std::mem::take(&mut self.draft);
        }
        self.completion = None;
    }

    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// **Tab**: the word being typed, completed -- a command's name as the
    /// first word, a player's name after it. A second Tab offers the next
    /// match; a word with one match gets a space after it, ready for the
    /// next.
    ///
    /// Names are matched without case and put in as the server spells
    /// them, since `/kick` and `/op` match without case but a log line
    /// reads better with the name as its owner chose it.
    pub fn complete(&mut self, commands: &[&str], players: &[String]) {
        if let Some(c) = &mut self.completion {
            if c.produced == self.input && c.options.len() > 1 {
                c.at = (c.at + 1) % c.options.len();
                self.input = format!("{}{}", c.head, c.options[c.at]);
                c.produced = self.input.clone();
                return;
            }
        }
        let (head, word) = match self.input.rfind(char::is_whitespace) {
            Some(at) => (self.input[..=at].to_string(), self.input[at + 1..].to_string()),
            None => (String::new(), self.input.clone()),
        };
        let first_word = head.trim().is_empty();
        let (slash, stem) = match word.strip_prefix('/') {
            Some(rest) if first_word => ("/", rest.to_string()),
            _ => ("", word.clone()),
        };
        let stem_lower = stem.to_lowercase();
        let options: Vec<String> = if first_word {
            commands
                .iter()
                .filter(|c| c.to_lowercase().starts_with(&stem_lower))
                .map(|c| format!("{slash}{c}"))
                .collect()
        } else {
            let mut names: Vec<String> =
                players.iter().filter(|p| p.to_lowercase().starts_with(&stem_lower)).cloned().collect();
            names.sort_by_key(|n| n.to_lowercase());
            names.dedup();
            names
        };
        match options.len() {
            0 => self.completion = None,
            1 => {
                self.input = format!("{head}{} ", options[0]);
                self.completion = None;
            }
            _ => {
                self.input = format!("{head}{}", options[0]);
                self.completion = Some(Completion { head, options, at: 0, produced: self.input.clone() });
            }
        }
    }
}
