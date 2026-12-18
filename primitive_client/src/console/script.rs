//! **The console's own language**: a few words, CS-cfg style.
//!
//! ## Why its own, and why this small
//!
//! The client deliberately links no script engine. Rhai was weighed for the
//! console and refused for the reason the server's plugins lost `eval`: an
//! engine is a whole language whose every corner is a thing a cfg file can
//! reach, and what a developer wants from a console is to say *which commands*
//! and *when* -- not to write programs. So the words are the CS ones a player
//! of shooters already has in their fingers (`alias`, `bind`, `exec`, `+`/`-`
//! for hold and release, `wait`), plus the three things a cfg has always
//! wanted and never had: a variable, a comparison and a count.
//!
//! Rejected:
//!
//! * **Rhai (or Lua).** A dependency the size of the console for a language
//!   nobody asked for, and a sandbox to keep shut by hand forever.
//! * **No language at all -- one command a line.** Then `bind F5 "view 8;
//!   shadows off"` needs a second mechanism for the `;`, `autoexec` needs a
//!   third for a file, and a hold-to-zoom needs a fourth. Each of those is
//!   the same few rules; they are written once here.
//!
//! ## What it is
//!
//! A script is statements separated by `;` or newlines; `//` comments to the
//! end of a line; a word is either bare or `"quoted"` (with `\"` and `\\` inside
//! quotes, so one alias can carry another's body). A bare word that is
//! `$name` is a variable's value. Statements are run from a queue a frame at a
//! time, so `wait` *postpones* the rest of its script instead of blocking the
//! frame -- see [`Machine::step`].
//!
//! ## What it cannot do, on purpose
//!
//! Everything a script does is a console command handed to [`Host::run`], or
//! one of the language's own words below. There is no file but a `cfg/` file
//! read through [`cfg_path`], no socket, and **no way in from the network**: a
//! [`Machine`] is fed by the console's input line, by a cfg file, and by a key
//! the player bound -- the three callers of [`Machine::submit`] -- and by
//! nothing a server can send.
//!
//! Every loop a script could build is bounded: aliases nest at most
//! [`MAX_DEPTH`] deep, a script runs at most [`STEPS_PER_FRAME`] statements a
//! frame and [`MAX_STEPS`] in all, a queue holds at most [`MAX_QUEUE`]
//! statements, and the text itself is at most [`MAX_SCRIPT_BYTES`]. A script
//! that reaches one of them stops with an error naming its file and line,
//! which is the difference between a typo and a frozen game.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::rc::Rc;

/// The longest script, typed or read from a file. A cfg is a page of
/// bindings; a file a hundred times that is a file that is not a cfg.
pub const MAX_SCRIPT_BYTES: usize = 64 * 1024;
/// How deep aliases (and `if`, `repeat` and `exec` bodies) may nest. Sixteen is
/// deeper than anybody writes by hand and shallow enough that an alias that
/// calls itself is stopped before it has done anything noticeable.
pub const MAX_DEPTH: u32 = 16;
/// Statements a frame, across every running script. **A budget, not an
/// error**: a script with more to do carries on next frame, so a long `exec`
/// costs a few frames instead of one long one.
pub const STEPS_PER_FRAME: u32 = 256;
/// Statements one script may run in all before it is stopped: the limit that
/// turns a loop with a `wait` in it -- which never trips the depth limit's
/// sibling, the frame budget -- into an error instead of a game that never
/// stops doing something.
pub const MAX_STEPS: u32 = 20_000;
/// Statements waiting in one script's queue. `repeat 1000 "repeat 1000 ..."`
/// is a million statements of memory before a single one has run.
pub const MAX_QUEUE: usize = 4096;
/// Scripts running at once. Every key press of a bind is one; a player
/// drumming on a bound key with a long `wait` in it would otherwise pile up
/// scripts without end.
pub const MAX_TASKS: usize = 32;
/// The largest `repeat`.
pub const MAX_REPEAT: u32 = 1000;
/// Variables and aliases each. A cfg that defines more is a cfg generating
/// names, which nothing here needs.
pub const MAX_NAMES: usize = 512;
/// The longest `wait`: ten minutes of frames at sixty, or ten minutes.
pub const MAX_WAIT_FRAMES: u32 = 36_000;
pub const MAX_WAIT_SECONDS: f32 = 600.0;

/// One word of a statement.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Written in quotes. A quoted word is never a variable, and is how a
    /// body of commands is carried whole to `alias`, `bind`, `if` and
    /// `repeat` -- whose `$` are then read when the body runs, not when it
    /// was written down.
    pub quoted: bool,
}

/// Where a statement came from: what the error message names.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    pub source: Rc<str>,
    pub line: u32,
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.source, self.line)
    }
}

/// One statement: a command and its arguments, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub words: Vec<Word>,
    pub origin: Origin,
}

/// What went wrong, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptError {
    pub origin: Origin,
    pub message: String,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.origin, self.message)
    }
}

impl ScriptError {
    fn at(origin: &Origin, message: impl Into<String>) -> Self {
        Self { origin: origin.clone(), message: message.into() }
    }
}

/// Splits a script into statements.
///
/// `source` and `first_line` are what an error names: `cfg/autoexec.cfg` and
/// 1 for a file, `console` for the input line, the alias's own definition for
/// an alias body -- so a typo three aliases deep is reported where it was
/// typed, not where it was run.
pub fn parse(text: &str, source: &str, first_line: u32) -> Result<Vec<Statement>, ScriptError> {
    let source: Rc<str> = Rc::from(source);
    let origin_at = |line| Origin { source: source.clone(), line };
    if text.len() > MAX_SCRIPT_BYTES {
        return Err(ScriptError::at(
            &origin_at(first_line),
            format!("the script is {} bytes; the most is {MAX_SCRIPT_BYTES}", text.len()),
        ));
    }
    let mut statements = Vec::new();
    let mut words: Vec<Word> = Vec::new();
    let mut word = String::new();
    // Whether `word` holds anything -- an empty pair of quotes is a word.
    let mut in_word = false;
    let mut line = first_line;
    let mut statement_line = first_line;
    let mut quote_opened = 0;
    let mut quoted = false;
    let mut chars = text.chars().peekable();

    let end_word = |words: &mut Vec<Word>, word: &mut String, in_word: &mut bool, quoted: bool| {
        if *in_word {
            words.push(Word { text: std::mem::take(word), quoted });
            *in_word = false;
        }
    };

    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' => {
                    end_word(&mut words, &mut word, &mut in_word, true);
                    quoted = false;
                }
                '\\' if matches!(chars.peek(), Some('"') | Some('\\')) => {
                    word.push(chars.next().unwrap_or('\\'));
                }
                '\n' => {
                    line += 1;
                    word.push('\n');
                }
                _ => word.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                // A quote straight after a bare word ends that word: `a"b"` is
                // two words, which is what the eye reads it as.
                end_word(&mut words, &mut word, &mut in_word, false);
                if words.is_empty() {
                    statement_line = line;
                }
                quoted = true;
                in_word = true;
                quote_opened = line;
            }
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        line += 1;
                        break;
                    }
                }
                end_word(&mut words, &mut word, &mut in_word, false);
                if !words.is_empty() {
                    statements.push(Statement { words: std::mem::take(&mut words), origin: origin_at(statement_line) });
                }
            }
            ';' | '\n' | '\r' => {
                end_word(&mut words, &mut word, &mut in_word, false);
                if !words.is_empty() {
                    statements.push(Statement { words: std::mem::take(&mut words), origin: origin_at(statement_line) });
                }
                if c == '\n' {
                    line += 1;
                }
            }
            c if c.is_whitespace() => end_word(&mut words, &mut word, &mut in_word, false),
            c => {
                if !in_word && words.is_empty() {
                    statement_line = line;
                }
                word.push(c);
                in_word = true;
            }
        }
    }
    if quoted {
        return Err(ScriptError::at(&origin_at(quote_opened), "a quote is opened here and never closed"));
    }
    end_word(&mut words, &mut word, &mut in_word, false);
    if !words.is_empty() {
        statements.push(Statement { words, origin: origin_at(statement_line) });
    }
    Ok(statements)
}

/// Why a name given to `exec` was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PathRefusal {
    Empty,
    /// `C:\...`, `/etc/...`, `\\server\...`.
    Absolute,
    /// A `..` anywhere: out of `cfg/` by the back door.
    Climbs,
    /// A character a file name of ours has no business holding.
    Strange(char),
}

impl fmt::Display for PathRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathRefusal::Empty => write!(f, "exec needs a file name"),
            PathRefusal::Absolute => write!(f, "exec reads only from cfg/ beside the game, not an absolute path"),
            PathRefusal::Climbs => write!(f, "exec reads only from cfg/ beside the game; '..' is refused"),
            PathRefusal::Strange(c) => write!(f, "'{c}' is not allowed in a cfg name"),
        }
    }
}

/// The file `exec name` reads, relative to `cfg/` beside the game: `name`
/// with `.cfg` added when it has no extension, and forward slashes.
///
/// **A pure function, so the refusal is tested without a file system.** The
/// rule is that nothing outside `cfg/` is read: no absolute path, no drive
/// letter, no `..` (anywhere, not only at the front -- `a/../../x` climbs
/// too), and no `:` (which on Windows is a drive or an alternate stream).
pub fn cfg_path(name: &str) -> Result<String, PathRefusal> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PathRefusal::Empty);
    }
    let unified = name.replace('\\', "/");
    if unified.starts_with('/') || unified.as_bytes().get(1) == Some(&b':') {
        return Err(PathRefusal::Absolute);
    }
    if let Some(c) = unified.chars().find(|c| matches!(c, ':' | '*' | '?' | '<' | '>' | '|' | '\0') || c.is_control()) {
        return Err(PathRefusal::Strange(c));
    }
    let parts: Vec<&str> = unified.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    if parts.is_empty() {
        return Err(PathRefusal::Empty);
    }
    if parts.contains(&"..") {
        return Err(PathRefusal::Climbs);
    }
    let mut path = parts.join("/");
    let file = parts.last().copied().unwrap_or_default();
    if !file.contains('.') {
        path.push_str(".cfg");
    }
    Ok(path)
}

/// How a line of output is meant: what colour the console draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// A command answering.
    Reply,
    /// Something went wrong.
    Error,
}

/// What the language asks of whoever runs it: the console commands, the
/// readable values, the cfg folder and somewhere to write.
///
/// A trait so the language can be tested with a host made of a `Vec` and a
/// `HashMap`, and so the game's host -- which holds the settings, the socket
/// and the renderer -- is the only thing that knows what a command *does*.
pub trait Host {
    /// Runs a console command. `Err` is said as an error at the statement's
    /// file and line, and stops the script.
    fn run(&mut self, name: &str, args: &[String]) -> Result<(), String>;
    /// Whether `name` is a console command -- so an alias cannot hide one.
    fn is_command(&self, name: &str) -> bool;
    /// A value the host offers as `$name`: the settings, the frame rate.
    fn var(&self, name: &str) -> Option<String>;
    /// Reads `cfg/<path>`, `path` already checked by [`cfg_path`].
    fn read_cfg(&mut self, path: &str) -> Result<String, String>;
    /// Whether `name` is a key `bind` understands.
    fn is_key(&self, name: &str) -> bool;
    /// Writes a line to the console.
    fn say(&mut self, said: Said, text: String);
}

/// A statement waiting to run, and how deep in aliases it was put there.
#[derive(Clone, Debug)]
struct Queued {
    statement: Statement,
    depth: u32,
}

/// What a script is waiting for before its next statement.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wait {
    None,
    Frames(u32),
    Seconds(f32),
}

/// One running script: a typed line, a cfg, a key press.
#[derive(Debug)]
struct Task {
    queue: VecDeque<Queued>,
    wait: Wait,
    steps: u32,
}

/// An alias's body, and where it was written.
#[derive(Clone, Debug)]
struct Alias {
    body: String,
    origin: Origin,
}

/// The words the language itself answers, before an alias or a command.
pub const WORDS: &[&str] = &[
    "alias", "unalias", "set", "add", "if", "repeat", "wait", "echo", "exec", "bind", "unbind", "vars",
];

/// What happened to a statement.
enum Done {
    Next,
    /// `wait`: this script stops here until its wait has passed.
    Yield,
}

/// The aliases, the variables, the binds, and the scripts running.
#[derive(Default)]
pub struct Machine {
    aliases: BTreeMap<String, Alias>,
    vars: BTreeMap<String, String>,
    binds: BTreeMap<String, String>,
    tasks: VecDeque<Task>,
}

impl Machine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a script: `text`, said to come from `source`.
    ///
    /// **Only the console's line, a cfg file and a bound key call this** --
    /// see the module note. Nothing runs until [`Machine::step`].
    pub fn submit(&mut self, text: &str, source: &str) -> Result<(), ScriptError> {
        let statements = parse(text, source, 1)?;
        if statements.is_empty() {
            return Ok(());
        }
        if self.tasks.len() >= MAX_TASKS {
            return Err(ScriptError::at(
                &statements[0].origin,
                format!("{MAX_TASKS} scripts are already running; this one was not started"),
            ));
        }
        if statements.len() > MAX_QUEUE {
            return Err(ScriptError::at(&statements[0].origin, format!("more than {MAX_QUEUE} statements")));
        }
        let queue = statements.into_iter().map(|statement| Queued { statement, depth: 0 }).collect();
        self.tasks.push_back(Task { queue, wait: Wait::None, steps: 0 });
        Ok(())
    }

    /// Whether anything is still running or waiting.
    pub fn busy(&self) -> bool {
        !self.tasks.is_empty()
    }

    /// Stops every running script: the console's own way out of a loop that
    /// is within the limits but is not what was wanted.
    pub fn stop_all(&mut self) -> usize {
        let n = self.tasks.len();
        self.tasks.clear();
        n
    }

    /// One frame's worth of every running script, `dt` seconds after the
    /// last.
    ///
    /// **Scripts take turns**, a statement budget shared between them: a
    /// bound key pressed while a long `exec` is running is answered this
    /// frame, not after the `exec`. Each keeps its own queue and its own
    /// wait, so a `wait` in one never holds up another.
    pub fn step(&mut self, host: &mut dyn Host, dt: f32) {
        let mut budget = STEPS_PER_FRAME;
        let count = self.tasks.len();
        for _ in 0..count {
            let Some(mut task) = self.tasks.pop_front() else { break };
            match task.wait {
                Wait::Frames(n) if n > 1 => {
                    task.wait = Wait::Frames(n - 1);
                    self.tasks.push_back(task);
                    continue;
                }
                // A hair of slack, so five frames of a tenth are half a
                // second and not five and a rounding error.
                Wait::Seconds(s) if s > dt + 1e-4 => {
                    task.wait = Wait::Seconds(s - dt);
                    self.tasks.push_back(task);
                    continue;
                }
                _ => task.wait = Wait::None,
            }
            let mut finished = false;
            while budget > 0 {
                let Some(queued) = task.queue.pop_front() else {
                    finished = true;
                    break;
                };
                budget -= 1;
                task.steps += 1;
                if task.steps > MAX_STEPS {
                    host.say(
                        Said::Error,
                        ScriptError::at(
                            &queued.statement.origin,
                            format!("stopped after {MAX_STEPS} statements -- a loop that does not end?"),
                        )
                        .to_string(),
                    );
                    finished = true;
                    break;
                }
                match self.execute(&queued, &mut task, host) {
                    Ok(Done::Next) => {}
                    Ok(Done::Yield) => break,
                    Err(error) => {
                        host.say(Said::Error, error.to_string());
                        finished = true;
                        break;
                    }
                }
            }
            if !finished && (task.wait != Wait::None || !task.queue.is_empty()) {
                self.tasks.push_back(task);
            }
        }
    }

    /// A key the player pressed or let go of, by `bind`'s name for it.
    ///
    /// **`+name` is held, `-name` is let go**, the way CS has it: a key bound
    /// to a lone `+zoom` runs `+zoom` down and `-zoom` up. Any other bind runs
    /// on the press only -- a key repeat is the caller's to filter.
    ///
    /// Returns whether the key is bound, so the caller can keep a bound key
    /// from also doing what it does in the world.
    pub fn key(&mut self, key: &str, pressed: bool) -> Result<bool, ScriptError> {
        let Some(body) = self.binds.get(&key.to_ascii_lowercase()).cloned() else {
            return Ok(false);
        };
        let source = format!("bind {key}");
        let trimmed = body.trim();
        let held = trimmed.starts_with('+') && !trimmed.contains([';', ' ', '\n', '"']);
        match (held, pressed) {
            (_, true) => self.submit(&body, &source)?,
            (true, false) => {
                let release = format!("-{}", trimmed[1..].to_ascii_lowercase());
                if self.aliases.contains_key(&release) {
                    self.submit(&release, &source)?;
                }
            }
            (false, false) => {}
        }
        Ok(true)
    }

    /// Every bind, key and body, for `bind` with no arguments and for saving.
    pub fn binds(&self) -> impl Iterator<Item = (&str, &str)> {
        self.binds.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Every alias's name, for completion.
    pub fn alias_names(&self) -> impl Iterator<Item = &str> {
        self.aliases.keys().map(String::as_str)
    }

    /// Every variable's name, for completion.
    pub fn var_names(&self) -> impl Iterator<Item = &str> {
        self.vars.keys().map(String::as_str)
    }

    /// A variable's value, for tests and for `$name` in the host.
    pub fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(&name.to_ascii_lowercase()).map(String::as_str)
    }

    /// The words of a statement with every bare `$name` read.
    ///
    /// The command's own name is lower-cased: `VIEW 8` is `view 8`, and a
    /// player who typed the capitals did not mean a different command.
    fn expand(&self, statement: &Statement, host: &dyn Host) -> Result<Vec<String>, ScriptError> {
        let mut out = Vec::with_capacity(statement.words.len());
        // The variable `set` and `add` write is named, not read: `set $n 2`
        // is about `n`, whatever `n` holds now.
        let names_a_variable = statement
            .words
            .first()
            .is_some_and(|w| !w.quoted && (w.text.eq_ignore_ascii_case("set") || w.text.eq_ignore_ascii_case("add")));
        for (index, word) in statement.words.iter().enumerate() {
            let read = !(names_a_variable && index == 1);
            let text = if read && !word.quoted && word.text.len() > 1 && word.text.starts_with('$') {
                let name = word.text[1..].to_ascii_lowercase();
                match self.vars.get(&name).cloned().or_else(|| host.var(&name)) {
                    Some(value) => value,
                    None => return Err(ScriptError::at(&statement.origin, format!("there is no variable ${name}"))),
                }
            } else {
                word.text.clone()
            };
            out.push(if index == 0 && !word.quoted { text.to_lowercase() } else { text });
        }
        Ok(out)
    }

    /// Puts `body` at the front of the script, to run next, one level deeper.
    fn run_next(
        &self,
        task: &mut Task,
        body: &str,
        source: &str,
        first_line: u32,
        depth: u32,
        at: &Origin,
    ) -> Result<(), ScriptError> {
        if depth > MAX_DEPTH {
            return Err(ScriptError::at(at, format!("nested more than {MAX_DEPTH} deep -- does an alias call itself?")));
        }
        let statements = parse(body, source, first_line)?;
        if task.queue.len() + statements.len() > MAX_QUEUE {
            return Err(ScriptError::at(at, format!("more than {MAX_QUEUE} statements waiting")));
        }
        for statement in statements.into_iter().rev() {
            task.queue.push_front(Queued { statement, depth });
        }
        Ok(())
    }

    fn execute(&mut self, queued: &Queued, task: &mut Task, host: &mut dyn Host) -> Result<Done, ScriptError> {
        let at = &queued.statement.origin;
        let args = self.expand(&queued.statement, host)?;
        let Some(name) = args.first().map(String::as_str) else {
            return Ok(Done::Next);
        };
        let rest = &args[1..];
        let usage = |text: &str| Err(ScriptError::at(at, format!("usage: {text}")));
        let deeper = queued.depth + 1;
        match name {
            "alias" => match rest {
                [] => {
                    if self.aliases.is_empty() {
                        host.say(Said::Reply, "no aliases".into());
                    }
                    for (name, alias) in &self.aliases {
                        host.say(Said::Reply, format!("{name} = \"{}\"", alias.body));
                    }
                }
                [name] => match self.aliases.get(&name.to_ascii_lowercase()) {
                    Some(alias) => host.say(Said::Reply, format!("{name} = \"{}\"", alias.body)),
                    None => return Err(ScriptError::at(at, format!("there is no alias '{name}'"))),
                },
                [name, body] => {
                    let name = name.to_ascii_lowercase();
                    if !is_name(name.trim_start_matches(['+', '-'])) {
                        return Err(ScriptError::at(at, format!("'{name}' cannot be an alias name")));
                    }
                    if WORDS.contains(&name.as_str()) || host.is_command(&name) {
                        return Err(ScriptError::at(at, format!("'{name}' is a command; an alias may not hide it")));
                    }
                    if !self.aliases.contains_key(&name) && self.aliases.len() >= MAX_NAMES {
                        return Err(ScriptError::at(at, format!("more than {MAX_NAMES} aliases")));
                    }
                    self.aliases.insert(name, Alias { body: body.clone(), origin: at.clone() });
                }
                _ => return usage("alias <name> \"<commands>\""),
            },
            "unalias" => match rest {
                [name] => {
                    if self.aliases.remove(&name.to_ascii_lowercase()).is_none() {
                        return Err(ScriptError::at(at, format!("there is no alias '{name}'")));
                    }
                }
                _ => return usage("unalias <name>"),
            },
            "set" => {
                let [var, value @ ..] = rest else { return usage("set $<name> <value>") };
                if value.is_empty() {
                    return usage("set $<name> <value>");
                }
                let var = var.trim_start_matches('$').to_ascii_lowercase();
                // A setting is set through its own command, so a script
                // that says `set $view 8` gets the same checks and the same
                // save as one that says `view 8`.
                if host.is_command(&var) && host.var(&var).is_some() {
                    host.run(&var, value).map_err(|e| ScriptError::at(at, e))?;
                    return Ok(Done::Next);
                }
                self.set_var(&var, value.join(" "), at)?;
            }
            "add" => {
                let [var, amount] = rest else { return usage("add $<name> <number>") };
                let var = var.trim_start_matches('$').to_ascii_lowercase();
                let Ok(amount) = amount.parse::<f64>() else {
                    return Err(ScriptError::at(at, format!("'{amount}' is not a number")));
                };
                let current = match self.vars.get(&var) {
                    Some(text) => text
                        .parse::<f64>()
                        .map_err(|_| ScriptError::at(at, format!("${var} is '{text}', not a number")))?,
                    None => 0.0,
                };
                self.set_var(&var, number_text(current + amount), at)?;
            }
            "vars" => {
                if self.vars.is_empty() {
                    host.say(Said::Reply, "no variables".into());
                }
                for (name, value) in &self.vars {
                    host.say(Said::Reply, format!("${name} = {value}"));
                }
            }
            "echo" => host.say(Said::Reply, rest.join(" ")),
            "if" => {
                let (a, op, b, then, otherwise) = match rest {
                    [a, op, b, then] => (a, op, b, then, None),
                    [a, op, b, then, word, otherwise] if word.eq_ignore_ascii_case("else") => {
                        (a, op, b, then, Some(otherwise))
                    }
                    _ => return usage("if <a> <==|!=|<|>|<=|>=> <b> \"<commands>\" [else \"<commands>\"]"),
                };
                let holds = compare(a, op, b).map_err(|e| ScriptError::at(at, e))?;
                let body = if holds { Some(then) } else { otherwise };
                if let Some(body) = body {
                    self.run_next(task, body, &at.source, at.line, deeper, at)?;
                }
            }
            "repeat" => {
                let [count, body] = rest else { return usage("repeat <count> \"<commands>\"") };
                let Ok(count) = count.parse::<u32>() else {
                    return Err(ScriptError::at(at, format!("'{count}' is not a count")));
                };
                if count > MAX_REPEAT {
                    return Err(ScriptError::at(at, format!("repeat goes to {MAX_REPEAT} at most")));
                }
                for _ in 0..count {
                    self.run_next(task, body, &at.source, at.line, deeper, at)?;
                }
            }
            "wait" => {
                task.wait = match rest {
                    [] => Wait::Frames(1),
                    [amount] => parse_wait(amount).map_err(|e| ScriptError::at(at, e))?,
                    _ => return usage("wait [<frames> | <seconds>s]"),
                };
                return Ok(Done::Yield);
            }
            "exec" => {
                let [file] = rest else { return usage("exec <file in cfg/>") };
                let path = cfg_path(file).map_err(|e| ScriptError::at(at, e.to_string()))?;
                let text = host.read_cfg(&path).map_err(|e| ScriptError::at(at, e))?;
                self.run_next(task, &text, &format!("cfg/{path}"), 1, deeper, at)?;
            }
            "bind" => match rest {
                [] => {
                    if self.binds.is_empty() {
                        host.say(Said::Reply, "no binds".into());
                    }
                    for (key, body) in &self.binds {
                        host.say(Said::Reply, format!("{key} = \"{body}\""));
                    }
                }
                [key] => match self.binds.get(&key.to_ascii_lowercase()) {
                    Some(body) => host.say(Said::Reply, format!("{key} = \"{body}\"")),
                    None => host.say(Said::Reply, format!("{key} is not bound")),
                },
                [key, body] => {
                    let key = key.to_ascii_lowercase();
                    if !host.is_key(&key) {
                        return Err(ScriptError::at(at, format!("'{key}' is not a key bind knows")));
                    }
                    self.binds.insert(key, body.clone());
                }
                _ => return usage("bind <key> \"<commands>\""),
            },
            "unbind" => match rest {
                [key] => {
                    if self.binds.remove(&key.to_ascii_lowercase()).is_none() {
                        host.say(Said::Reply, format!("{key} was not bound"));
                    }
                }
                _ => return usage("unbind <key>"),
            },
            _ => {
                if let Some(alias) = self.aliases.get(name).cloned() {
                    self.run_next(task, &alias.body, &alias.origin.source, alias.origin.line, deeper, at)?;
                } else {
                    host.run(name, rest).map_err(|e| ScriptError::at(at, e))?;
                }
            }
        }
        Ok(Done::Next)
    }

    fn set_var(&mut self, name: &str, value: String, at: &Origin) -> Result<(), ScriptError> {
        if !is_name(name) {
            return Err(ScriptError::at(at, format!("'{name}' cannot be a variable name")));
        }
        if !self.vars.contains_key(name) && self.vars.len() >= MAX_NAMES {
            return Err(ScriptError::at(at, format!("more than {MAX_NAMES} variables")));
        }
        self.vars.insert(name.to_owned(), value);
        Ok(())
    }
}

/// Letters, digits and `_`, not starting with a digit.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A number as a script reads it back: `3`, not `3.0`.
fn number_text(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// `if`'s comparison: numbers when both sides are numbers, text otherwise --
/// and text has only `==` and `!=`, because "is `soft` less than `off`" is a
/// question with an answer nobody meant.
fn compare(a: &str, op: &str, b: &str) -> Result<bool, String> {
    if let (Ok(x), Ok(y)) = (a.parse::<f64>(), b.parse::<f64>()) {
        return Ok(match op {
            "==" => x == y,
            "!=" => x != y,
            "<" => x < y,
            ">" => x > y,
            "<=" => x <= y,
            ">=" => x >= y,
            _ => return Err(format!("'{op}' is not a comparison: == != < > <= >=")),
        });
    }
    match op {
        "==" => Ok(a.eq_ignore_ascii_case(b)),
        "!=" => Ok(!a.eq_ignore_ascii_case(b)),
        "<" | ">" | "<=" | ">=" => Err(format!("'{a}' {op} '{b}': only numbers are ordered")),
        _ => Err(format!("'{op}' is not a comparison: == != < > <= >=")),
    }
}

/// `wait`'s argument: frames, or seconds with an `s`.
fn parse_wait(amount: &str) -> Result<Wait, String> {
    if let Some(seconds) = amount.strip_suffix('s') {
        let seconds: f32 = seconds.parse().map_err(|_| format!("'{amount}' is not a time: 2s, 0.5s"))?;
        if !(0.0..=MAX_WAIT_SECONDS).contains(&seconds) {
            return Err(format!("a wait is 0 to {MAX_WAIT_SECONDS} seconds"));
        }
        return Ok(Wait::Seconds(seconds));
    }
    let frames: u32 = amount.parse().map_err(|_| format!("'{amount}' is not a number of frames"))?;
    if frames > MAX_WAIT_FRAMES {
        return Err(format!("a wait is at most {MAX_WAIT_FRAMES} frames"));
    }
    Ok(if frames == 0 { Wait::None } else { Wait::Frames(frames) })
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
