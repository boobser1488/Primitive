//! The pages about files: what extends the server, the world's saves and
//! backups, and the editors for the settings file and the plugins' scripts.

use std::path::{Path, PathBuf};

use primitive_server::admin::{BackupInfo, Ticket};
use primitive_shared::protocol::ExtensionList;

use crate::source::{RustModRow, Source};

/// Console lines sent from a page, and the answers that came back.
#[derive(Default)]
pub struct Answers {
    pending: Vec<(String, Ticket)>,
    pub said: Vec<String>,
}

impl Answers {
    pub fn send(&mut self, line: String, src: &dyn Source) {
        self.pending.push((line.clone(), src.submit(&line)));
    }

    pub fn collect(&mut self) {
        let mut done = Vec::new();
        self.pending.retain(|(line, ticket)| match ticket.answer() {
            Some(answer) => {
                done.push(format!("{line} -- {}", answer.join(" ")));
                false
            }
            None => true,
        });
        for line in done {
            self.say(line);
        }
    }

    pub fn say(&mut self, line: String) {
        self.said.push(line);
        if self.said.len() > 8 {
            self.said.remove(0);
        }
    }

    pub fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }
}

// ------------------------------------------------------------- extensions

#[derive(Default)]
pub struct ExtensionsPanel {
    pub list: Option<ExtensionList>,
    pub rust_mods: Vec<RustModRow>,
    pub answers: Answers,
}

impl ExtensionsPanel {
    pub fn refresh(&mut self, src: &dyn Source) {
        self.list = Some(src.extensions());
        self.rust_mods = src.rust_mods();
    }

    /// Compiles a plugin's script again: the one thing the server can
    /// reload. A native mod is never unloaded (`rustmod::RustModSet` and
    /// `logic::mods::Gate` say why), so it is offered no button.
    pub fn reload(&mut self, plugin: &str, src: &dyn Source) {
        self.answers.send(format!("/reload {plugin}"), src);
    }

    pub fn collect_answers(&mut self) {
        self.answers.collect();
    }
}

// ------------------------------------------------------------- world

#[derive(Default)]
pub struct WorldPanel {
    pub backups: Vec<BackupInfo>,
    /// The name typed for the next backup; empty is "now".
    pub name: String,
    pub answers: Answers,
}

impl WorldPanel {
    pub fn refresh(&mut self, src: &dyn Source) {
        self.backups = src.backups();
    }

    pub fn save(&mut self, src: &dyn Source) {
        self.answers.send("/save".to_string(), src);
    }

    /// A backup, through the server's own save: `/backup`, so the copy is
    /// of one moment (`stores::backup`) and never of a half-written world.
    pub fn backup(&mut self, src: &dyn Source) {
        let name = self.name.trim();
        let line = if name.is_empty() { "/backup".to_string() } else { format!("/backup {name}") };
        self.answers.send(line, src);
        self.name.clear();
    }

    /// Asks for `name` to be put in the world's place at the next start.
    /// Not now: see `admin::schedule_restore` for why a running world is
    /// never replaced under its players.
    pub fn restore(&mut self, name: &str, src: &dyn Source) {
        self.answers.send(format!("/restore {name}"), src);
    }

    pub fn collect_answers(&mut self) {
        self.answers.collect();
    }
}

// ------------------------------------------------------------- editors

/// What a file is, for the colours and for what Save does after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// The server's settings: checked as settings before it is written.
    Settings,
    /// A plugin's script: Save offers `/reload <plugin>`.
    Script { plugin: String },
    /// A plugin's manifest.
    Manifest { plugin: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct EditorFile {
    pub label: String,
    pub path: PathBuf,
    pub kind: FileKind,
}

pub struct Editors {
    pub files: Vec<EditorFile>,
    /// The file open, by index into `files`.
    pub open: Option<usize>,
    pub text: String,
    /// The text as last read or written: unsaved when it differs.
    original: String,
    pub message: Option<(bool, String)>,
    pub answers: Answers,
}

/// A plugin folder's name as its manifest gives it -- what `/reload` takes.
fn plugin_name(folder: &Path) -> Option<String> {
    let text = std::fs::read_to_string(folder.join("plugin.toml")).ok()?;
    let table: toml::Table = text.parse().ok()?;
    table.get("name")?.as_str().map(str::to_string)
}

impl Editors {
    /// The files there are to edit: the settings file, then every plugin's
    /// manifest and scripts, by folder. The welcome plugin's script is the
    /// server's welcome message -- there is no MOTD of the server's own --
    /// and it is named so.
    pub fn scan(src: &dyn Source) -> Editors {
        let mut files = vec![EditorFile {
            label: format!("server settings ({})", src.settings_path().display()),
            path: src.settings_path(),
            kind: FileKind::Settings,
        }];
        let mut folders: Vec<PathBuf> = std::fs::read_dir(src.plugin_dir())
            .map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
            .unwrap_or_default();
        folders.sort();
        for folder in folders {
            let Some(plugin) = plugin_name(&folder) else { continue };
            let folder_name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            files.push(EditorFile {
                label: format!("{folder_name}/plugin.toml"),
                path: folder.join("plugin.toml"),
                kind: FileKind::Manifest { plugin: plugin.clone() },
            });
            let mut scripts: Vec<PathBuf> = std::fs::read_dir(&folder)
                .map(|entries| {
                    entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rhai")).collect()
                })
                .unwrap_or_default();
            scripts.sort();
            for script in scripts {
                let file = script.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let welcome = if folder_name == "welcome" { "  -- the welcome message" } else { "" };
                files.push(EditorFile {
                    label: format!("{folder_name}/{file}{welcome}"),
                    path: script,
                    kind: FileKind::Script { plugin: plugin.clone() },
                });
            }
        }
        Editors { files, open: None, text: String::new(), original: String::new(), message: None, answers: Answers::default() }
    }

    pub fn is_dirty(&self) -> bool {
        self.open.is_some() && self.text != self.original
    }

    /// Opens file `i`. Refused while the open one has unsaved changes,
    /// rather than dropping them: the one click that loses an hour.
    pub fn open(&mut self, i: usize) -> Result<(), String> {
        if self.is_dirty() && self.open != Some(i) {
            let why = "the open file has changes: save or revert it first".to_string();
            self.message = Some((false, why.clone()));
            return Err(why);
        }
        let file = self.files.get(i).ok_or("no such file")?;
        let text = std::fs::read_to_string(&file.path).or_else(|e| {
            // A settings file not written yet is an empty one.
            if file.kind == FileKind::Settings && e.kind() == std::io::ErrorKind::NotFound {
                Ok(String::new())
            } else {
                Err(format!("{}: {e}", file.path.display()))
            }
        })?;
        self.open = Some(i);
        self.text = text.clone();
        self.original = text;
        self.message = None;
        Ok(())
    }

    pub fn revert(&mut self) {
        self.text = self.original.clone();
        self.message = None;
    }

    /// Writes the open file, whole. The settings file is read as settings
    /// first and refused if it would not be one: a typo saved here would be
    /// a server that starts on its defaults (`load_or_default` says so and
    /// carries on), which is a world on another seed. A manifest is read as
    /// TOML for the same reason. A script is written as it is -- Rhai is
    /// checked by `/reload`, which keeps the old script running if the new
    /// one does not compile.
    pub fn save(&mut self) -> Result<String, String> {
        let file = self.open.and_then(|i| self.files.get(i)).cloned().ok_or("no file is open")?;
        let checked = match &file.kind {
            FileKind::Settings => toml::from_str::<primitive_server::settings::ServerSettings>(&self.text)
                .map(|_| ())
                .map_err(|e| format!("not saved: the settings would not read ({})", e.message())),
            FileKind::Manifest { .. } => self
                .text
                .parse::<toml::Table>()
                .map(|_| ())
                .map_err(|e| format!("not saved: not a manifest ({})", e.message())),
            FileKind::Script { .. } => Ok(()),
        };
        let result = checked.and_then(|()| crate::panel::settings::write_whole(&file.path, &self.text)).map(|()| {
            self.original = self.text.clone();
            match file.kind {
                FileKind::Settings => format!("saved {}; the server reads it at its next start", file.path.display()),
                _ => format!("saved {}", file.path.display()),
            }
        });
        self.message = Some((result.is_ok(), result.clone().unwrap_or_else(|e| e)));
        result
    }

    /// The plugin the open file belongs to, which Reload reloads.
    pub fn plugin(&self) -> Option<&str> {
        match &self.files.get(self.open?)?.kind {
            FileKind::Script { plugin } | FileKind::Manifest { plugin } => Some(plugin),
            FileKind::Settings => None,
        }
    }

    pub fn reload(&mut self, src: &dyn Source) {
        if let Some(plugin) = self.plugin().map(str::to_string) {
            self.answers.send(format!("/reload {plugin}"), src);
        }
    }

    pub fn language(&self) -> Language {
        match self.open.and_then(|i| self.files.get(i)).map(|f| &f.kind) {
            Some(FileKind::Script { .. }) => Language::Rhai,
            _ => Language::Toml,
        }
    }
}

// ------------------------------------------------------------- colours

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Toml,
    Rhai,
}

/// What a stretch of source is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token {
    Plain,
    Comment,
    String,
    Number,
    Keyword,
    /// A TOML section header or a key.
    Name,
}

const RHAI_KEYWORDS: &[&str] = &[
    "fn", "let", "const", "if", "else", "while", "loop", "for", "in", "return", "break", "continue", "true", "false",
    "switch", "throw", "try", "catch", "import", "export", "as", "private", "this", "do", "until",
];

/// **Syntax colours, cheaply**: a scan a line at a time that knows comments,
/// strings, numbers and words, and nothing about grammar. Enough to see a
/// string left open or a line commented out, which is what colour is for in
/// a ten-line script; a real parser would be the Rhai engine's, in the
/// server, and `/reload` already asks it.
pub fn highlight(text: &str, language: Language) -> Vec<(std::ops::Range<usize>, Token)> {
    let mut out: Vec<(std::ops::Range<usize>, Token)> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut line_start = true;
    while i < bytes.len() {
        let c = bytes[i];
        let start = i;
        let comment = match language {
            Language::Toml => c == b'#',
            Language::Rhai => c == b'/' && bytes.get(i + 1) == Some(&b'/'),
        };
        let token = if comment {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            Token::Comment
        } else if c == b'"' || (c == b'`' && language == Language::Rhai) {
            i += 1;
            while i < bytes.len() && bytes[i] != c && bytes[i] != b'\n' {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(bytes.len());
            Token::String
        } else if c.is_ascii_digit() {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_') {
                i += 1;
            }
            Token::Number
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.') {
                i += 1;
            }
            let word = &text[start..i];
            match language {
                Language::Rhai if RHAI_KEYWORDS.contains(&word) => Token::Keyword,
                Language::Toml if word == "true" || word == "false" => Token::Keyword,
                Language::Toml if line_start => Token::Name,
                _ => Token::Plain,
            }
        } else if c == b'[' && language == Language::Toml && line_start {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b']' {
                i += 1;
            }
            i = (i + 1).min(bytes.len());
            Token::Name
        } else {
            // One character, whole: never split a UTF-8 sequence.
            i += text[i..].chars().next().map_or(1, char::len_utf8);
            Token::Plain
        };
        if c == b'\n' {
            line_start = true;
        } else if !c.is_ascii_whitespace() {
            line_start = false;
        }
        match out.last_mut() {
            Some((range, last)) if *last == token && range.end == start => range.end = i,
            _ => out.push((start..i, token)),
        }
    }
    out
}
