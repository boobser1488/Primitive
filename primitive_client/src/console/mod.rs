//! **The developer console**: the game's log, a line to type commands into,
//! and a small language to put them in files and on keys.
//!
//! ## What it is for, and what chat is for
//!
//! Chat stays chat: what people say, and the server's `/commands`. The
//! console is for the person *working on* the game -- measuring a frame,
//! flipping a setting forty times while looking at the same hill, binding a
//! benchmark to a key -- and it is off unless the settings say otherwise
//! (`ClientSettings::dev_console`). It opens on the key left of 1, matched
//! by position (`platform::Key::Backquote`), never by the letter that key
//! types on whatever layout is up.
//!
//! ## Where its parts are
//!
//! * [`script`] -- the language: pure, no window, no world, tested alone.
//! * [`commands`] -- what the words *do*: the settings as variables, the
//!   measurements, the server's commands, every one of them going through
//!   the same door the menu or the chat box uses ([`commands::Game`]).
//! * [`draw`] -- the overlay and its hit-tests, the exact inverse of each
//!   other.
//! * here -- the open/shut state, the line being typed, the log and its
//!   copy of everything the process prints ([`copy_line`]).
//!
//! ## Not on a phone
//!
//! A phone has no key left of 1 and no keyboard to type a command on, and a
//! console it could not open would be a settings row that does nothing.
//! There is no row there (`menu::Setting::DevConsole` is left off the page)
//! and nothing opens it: [`available`] is false on Android.

pub mod commands;
pub mod draw;
pub mod script;

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

use crate::platform::Key;
use crate::ui::field::{Motion, TextField};

pub use script::Said;

/// Whether this build has a developer console at all: every desktop, and
/// never a phone. See the module note.
pub const fn available() -> bool {
    !cfg!(target_os = "android")
}

/// How many lines the log keeps. Enough for a minute of `[F3]` lines and
/// the commands between them; beyond it the oldest go.
pub const LOG_LINES: usize = 2000;
/// How many typed lines Up and Down walk back through.
const HISTORY: usize = 100;
/// The longest line the box takes. Longer than chat's: a command line is
/// sometimes a whole alias.
pub const MAX_INPUT: usize = 512;

/// What kind of line the log holds: what colour it is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// What the process printed: `[F3]`, `[opt]`, the server's lines.
    Printed,
    /// A line the player typed, as it was typed.
    Typed,
    /// A command answering.
    Reply,
    /// Something refused or broken.
    Error,
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub kind: Kind,
}

/// Everything the process printed since the console last looked, waiting to
/// be read: written by the copy's thread (`platform::console::mirror`),
/// drained by the frame ([`Console::take_printed`]).
static PRINTED: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

/// The copy's sink: one printed line. A plain function, for
/// `platform::console::Sink`'s reason.
pub fn copy_line(line: &str) {
    let mut printed = PRINTED.lock().unwrap_or_else(|e| e.into_inner());
    if printed.len() >= LOG_LINES {
        printed.pop_front();
    }
    printed.push_back(line.to_owned());
}

/// Whether the copy of the process's output is on: set once by
/// [`start_copy`].
static COPYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts copying what the process prints into the console's log. Called
/// once, by the game at startup, and only where there is a console -- so a
/// test binary, whose output the harness captures, never has its standard
/// handles swapped under it.
pub fn start_copy() {
    if available() {
        let on = crate::platform::console::mirror(copy_line);
        COPYING.store(on, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Whether what is printed comes back to the page by itself.
pub fn mirrored() -> bool {
    COPYING.load(std::sync::atomic::Ordering::Relaxed)
}

/// A measurement under way: `bench <seconds>`. See [`commands::Bench`].
pub use commands::Bench;

/// The console's state apart from its language: what is on the page, what
/// is being typed, what is being measured.
#[derive(Default)]
pub struct State {
    pub open: bool,
    pub input: TextField,
    pub log: VecDeque<Line>,
    /// Rows the page is scrolled up from the newest line.
    pub scroll: usize,
    /// How far up the page can scroll, worked out when it was last drawn
    /// (`draw::build_into`), where the rows exist.
    pub max_scroll: std::cell::Cell<usize>,
    history: Vec<String>,
    recall: Option<usize>,
    /// The candidates Tab is walking, which one it is on, and where in the
    /// line the word being finished starts -- kept, because after the first
    /// Tab the line ends in a space and the word under the caret is empty.
    completion: Option<(Vec<String>, usize, usize)>,
    /// Changes every time the page changes, for the interface's key.
    pub generation: u64,
    opened_at: Option<Instant>,
    pub bench: Option<Bench>,
    /// `chunks` -- the chunk edges round the player, drawn in the world.
    pub chunk_borders: bool,
}

impl State {
    /// Writes a line to the log.
    pub fn say(&mut self, kind: Kind, text: impl Into<String>) {
        let text: String = text.into();
        // A reply of several lines is several rows of the log, each wrapped
        // on its own.
        for part in text.split('\n') {
            if self.log.len() >= LOG_LINES {
                self.log.pop_front();
            }
            self.log.push_back(Line { text: part.trim_end_matches('\r').to_owned(), kind });
        }
        // A page scrolled up stays on what it was showing: new lines arrive
        // under it, not in front of it.
        if self.scroll > 0 {
            self.scroll += 1;
        }
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.log.clear();
        self.scroll = 0;
        self.generation = self.generation.wrapping_add(1);
    }

    fn touched(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }
}

/// The developer console.
#[derive(Default)]
pub struct Console {
    pub(crate) selecting: bool,
    pub machine: script::Machine,
    pub state: State,
}

/// What a key did to the console, for whoever holds the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyed {
    /// Not the console's: the key goes on to the rest of the game.
    Passed,
    /// The console took it.
    Taken,
    /// The console opened on it: release the cursor.
    Opened,
    /// The console shut on it: the world may have the cursor back.
    Closed,
}

impl Console {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_open(&self) -> bool {
        self.state.open
    }

    pub fn open(&mut self, now: Instant) {
        self.state.open = true;
        self.state.opened_at = Some(now);
        self.state.touched();
    }

    pub fn close(&mut self) {
        self.selecting = false;
        self.state.open = false;
        self.state.completion = None;
        self.state.touched();
    }

    /// A key, as the frame's keyboard handler sees it.
    ///
    /// **The toggle is matched before anything reads the text**, which is
    /// how the key's own character -- a backquote, `ё` -- is kept out of the
    /// line: the event that opens or closes the console is answered here
    /// whole and its text is never typed. `enabled` is the setting: shut,
    /// the key does nothing at all and falls through to the game.
    ///
    /// `ime_owns_text` is the platform's: while an input method owns the
    /// field (a phone's), editing keys are its, as they are the chat box's.
    /// No phone has a console today, and the rule is kept anyway because a
    /// tablet with a keyboard is a phone with a key left of 1.
    #[allow(clippy::too_many_arguments)]
    pub fn key(
        &mut self,
        enabled: bool,
        key: Option<Key>,
        text: crate::platform::Text,
        pressed: bool,
        repeat: bool,
        shift: bool,
        ctrl: bool,
        ime_owns_text: bool,
        now: Instant,
    ) -> Keyed {
        if !enabled || !available() {
            return Keyed::Passed;
        }
        if key == Some(Key::Backquote) {
            if !pressed || repeat {
                return if self.state.open { Keyed::Taken } else { Keyed::Passed };
            }
            return if self.state.open {
                self.close();
                Keyed::Closed
            } else {
                self.open(now);
                Keyed::Opened
            };
        }
        if !self.state.open {
            return Keyed::Passed;
        }
        if !pressed {
            return Keyed::Taken;
        }
        if !ime_owns_text && !(ctrl && matches!(key, Some(Key::KeyA | Key::KeyC | Key::KeyX | Key::KeyV | Key::KeyL))) {
            for c in text.chars() {
                self.type_char(c);
            }
        }
        let Some(code) = key else { return Keyed::Taken };
        if ime_owns_text
            && matches!(code, Key::Backspace | Key::Delete | Key::Home | Key::End | Key::ArrowLeft | Key::ArrowRight)
        {
            return Keyed::Taken;
        }
        let motion = |plain, word| if ctrl { word } else { plain };
        match code {
            Key::Escape => {
                self.close();
                return Keyed::Closed;
            }
            Key::Enter | Key::NumpadEnter if !repeat => self.submit(),
            Key::Backspace => self.edit(|f| if ctrl { f.backspace_word() } else { f.backspace() }),
            Key::Delete => self.edit(|f| if ctrl { f.delete_word() } else { f.delete() }),
            Key::ArrowLeft => self.edit(|f| f.move_caret(motion(Motion::Left, Motion::WordLeft), shift)),
            Key::ArrowRight => self.edit(|f| f.move_caret(motion(Motion::Right, Motion::WordRight), shift)),
            Key::Home => self.edit(|f| f.move_caret(Motion::Home, shift)),
            Key::End => self.edit(|f| f.move_caret(Motion::End, shift)),
            Key::KeyA if ctrl => self.edit(TextField::select_all),
            Key::KeyC | Key::KeyX if ctrl && !ime_owns_text => {
                if let Some(text) = self.state.input.selected_text() {
                    crate::platform::clipboard::set_text(text);
                    if code == Key::KeyX {
                        self.edit(TextField::delete);
                    }
                }
            }
            Key::KeyV if ctrl && !ime_owns_text => {
                if let Some(pasted) = crate::platform::clipboard::text() {
                    for c in pasted.chars().filter(|c| *c != '\n' && *c != '\r') {
                        self.type_char(c);
                    }
                }
            }
            // `Ctrl+L`, the shell's: a clean page without a command.
            Key::KeyL if ctrl => self.state.clear(),
            Key::Tab => self.complete(shift),
            Key::ArrowUp => self.recall(-1),
            Key::ArrowDown => self.recall(1),
            Key::PageUp => self.scroll_by(self.page_rows() as i32),
            Key::PageDown => self.scroll_by(-(self.page_rows() as i32)),
            _ => {}
        }
        Keyed::Taken
    }

    fn page_rows(&self) -> usize {
        draw::PAGE_ROWS
    }

    /// One character typed into the line.
    pub fn type_char(&mut self, c: char) {
        // The font's own list is the filter, as it is the chat box's: a
        // character with no glyph would draw as a hole, and a control
        // character in a command is a mistake.
        if !crate::engine::texture::has_glyph(c) && c != ' ' {
            return;
        }
        if self.state.input.chars() >= MAX_INPUT && self.state.input.selection().is_none() {
            return;
        }
        self.state.input.insert(c);
        self.state.recall = None;
        self.state.completion = None;
        self.state.touched();
    }

    fn edit(&mut self, change: impl FnOnce(&mut TextField)) {
        change(&mut self.state.input);
        self.state.completion = None;
        self.state.touched();
    }

    pub fn point(&mut self, at: usize, extend: bool) {
        self.edit(|f| if extend { f.extend_to(at) } else { f.place_caret(at) });
    }

    /// What is typed, for a platform's editor and for tests.
    pub fn typed_text(&self) -> &str {
        self.state.input.text()
    }

    /// Sends the typed line to the language, and remembers it.
    pub fn submit(&mut self) {
        let line = self.state.input.text().trim().to_owned();
        self.state.input.clear();
        self.state.recall = None;
        self.state.completion = None;
        self.state.scroll = 0;
        if line.is_empty() {
            self.state.touched();
            return;
        }
        if self.state.history.last() != Some(&line) {
            if self.state.history.len() >= HISTORY {
                self.state.history.remove(0);
            }
            self.state.history.push(line.clone());
        }
        self.state.say(Kind::Typed, format!("> {line}"));
        self.run(&line, "console");
    }

    /// Starts a script, saying in the log why it could not be started if it
    /// could not. The typed line, an `autoexec`, a bound key -- every way a
    /// script begins comes through here or [`Console::key_bound`].
    pub fn run(&mut self, text: &str, source: &str) {
        if let Err(error) = self.machine.submit(text, source) {
            self.state.say(Kind::Error, error.to_string());
        }
    }

    /// A key the world saw, for `bind`: true if a bind took it, in which
    /// case the world should not also act on it.
    ///
    /// Keys only while the console is shut -- with it open, the keys are
    /// typing -- and never the console's own key.
    pub fn key_bound(&mut self, key: Key, pressed: bool, repeat: bool) -> bool {
        if self.state.open || repeat || key == Key::Backquote {
            return false;
        }
        let Some(name) = commands::key_name(key) else { return false };
        match self.machine.key(name, pressed) {
            Ok(bound) => bound,
            Err(error) => {
                self.state.say(Kind::Error, error.to_string());
                true
            }
        }
    }

    /// Up and Down through what was typed, as the chat box walks its own.
    pub fn recall(&mut self, delta: i32) {
        if self.state.history.is_empty() {
            return;
        }
        let last = self.state.history.len() - 1;
        let next = match (self.state.recall, delta) {
            (None, d) if d < 0 => Some(last),
            (None, _) => None,
            (Some(at), d) if d < 0 => Some(at.saturating_sub(1)),
            (Some(at), _) if at >= last => None,
            (Some(at), _) => Some(at + 1),
        };
        self.state.recall = next;
        let line = next.and_then(|at| self.state.history.get(at)).cloned().unwrap_or_default();
        self.state.input = TextField::with(line);
        self.state.completion = None;
        self.state.touched();
    }

    /// Moves the page `rows` up (positive) or down.
    pub fn scroll_by(&mut self, rows: i32) {
        let ceiling = self.state.max_scroll.get();
        let next = (self.state.scroll as i64 + rows as i64).clamp(0, ceiling as i64) as usize;
        if next != self.state.scroll {
            self.state.scroll = next;
            self.state.touched();
        }
    }

    /// What Tab would offer for the word under the caret, best first.
    pub fn candidates(&self) -> Vec<String> {
        let text = self.state.input.text();
        let (start, word) = word_under_caret(text);
        let first_word = text.split_whitespace().next().unwrap_or("");
        // After `;` a new statement starts, and its first word is a command
        // again.
        let statement = text[..start].rsplit(';').next().unwrap_or("");
        let at_first = statement.split_whitespace().next().is_none();
        let first_word = if text[..start].contains(';') {
            statement.split_whitespace().next().unwrap_or("")
        } else {
            first_word
        };
        let lower = word.to_ascii_lowercase();
        let mut found: Vec<String> = if let Some(var) = lower.strip_prefix('$') {
            commands::variable_names(&self.machine)
                .into_iter()
                .filter(|n| n.starts_with(var))
                .map(|n| format!("${n}"))
                .collect()
        } else if at_first {
            commands::command_names(&self.machine).into_iter().filter(|n| n.starts_with(&lower)).collect()
        } else {
            commands::argument_names(&first_word.to_ascii_lowercase(), &self.machine)
                .into_iter()
                .filter(|n| n.starts_with(&lower))
                .collect()
        };
        found.sort();
        found.dedup();
        found
    }

    /// Finishes the word under the caret: the first candidate, and the next
    /// one on each Tab after (Shift for the one before).
    pub fn complete(&mut self, backward: bool) {
        let (list, index, start) = match self.state.completion.take() {
            Some((list, index, start)) if !list.is_empty() => {
                let n = list.len();
                let index = if backward { (index + n - 1) % n } else { (index + 1) % n };
                (list, index, start)
            }
            _ => {
                let list = self.candidates();
                if list.is_empty() {
                    return;
                }
                let index = if backward { list.len() - 1 } else { 0 };
                (list, index, word_under_caret(self.state.input.text()).0)
            }
        };
        self.place_at(start, &list[index].clone());
        self.state.completion = Some((list, index, start));
        self.state.touched();
    }

    /// Puts `word` in place of the word under the caret.
    pub fn place_candidate(&mut self, word: &str) {
        let start = word_under_caret(self.state.input.text()).0;
        self.place_at(start, word);
    }

    /// Puts `word` in the line from `start` to its end.
    fn place_at(&mut self, start: usize, word: &str) {
        let text = self.state.input.text().to_owned();
        let mut line = text[..start.min(text.len())].to_owned();
        line.push_str(word);
        line.push(' ');
        self.state.input = TextField::with(line);
    }

    /// The list Tab is walking, and which of it is chosen -- what the
    /// overlay draws under the line. Before the first Tab, what Tab would
    /// offer, once something has been typed.
    pub fn shown_completion(&self) -> (Vec<String>, Option<usize>) {
        match &self.state.completion {
            Some((list, index, _)) => (list.clone(), Some(*index)),
            None if !self.state.input.text().trim().is_empty() => (self.candidates(), None),
            None => (Vec::new(), None),
        }
    }

    /// A candidate clicked under the line.
    pub fn pick(&mut self, index: usize) {
        let (list, _) = self.shown_completion();
        if let Some(word) = list.get(index) {
            self.place_candidate(&word.clone());
            self.state.completion = None;
            self.state.touched();
        }
    }

    /// Moves what the process printed into the log.
    pub fn take_printed(&mut self) {
        let lines: Vec<String> = {
            let mut printed = PRINTED.lock().unwrap_or_else(|e| e.into_inner());
            printed.drain(..).collect()
        };
        for line in lines {
            self.state.say(Kind::Printed, line);
        }
    }

    /// Whether the caret is lit, for the blink.
    pub fn caret_on(&self, now: Instant) -> bool {
        self.state.opened_at.is_none_or(|at| (now.duration_since(at).as_millis() / 530).is_multiple_of(2))
    }

    /// What the interface's key needs to know to redraw when the console
    /// changed: whether it is open, the page and the line, and the blink.
    pub fn ui_key(&self, now: Instant) -> u64 {
        if !self.state.open {
            return 0;
        }
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |value: u64| {
            hash ^= value;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        };
        mix(1);
        mix(self.state.generation);
        mix(self.state.scroll as u64);
        mix(self.state.input.caret() as u64);
        mix(u64::from(self.caret_on(now)));
        hash
    }
}

/// Where the word under the caret starts, and the word up to the caret.
fn word_under_caret(text: &str) -> (usize, &str) {
    let start = text.rfind(|c: char| c.is_whitespace() || c == ';').map_or(0, |at| at + 1);
    (start, &text[start..])
}

#[cfg(test)]
#[path = "console_tests.rs"]
mod tests;
