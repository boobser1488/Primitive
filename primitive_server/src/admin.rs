//! **The operator's API, for any mod**: what the server's own console can
//! see and do, handed to code that is not the console.
//!
//! The terminal an operator types into was the only door to the server's
//! log and its commands, and a mod that wanted to show either -- ServerGui+
//! (`mods/servergui`) was the first -- had nothing to read: the log was
//! `println!` and nothing else, a command was a line on stdin. This module is
//! the smallest set of things such a mod needs, written for any of them:
//!
//! | what | where | for |
//! |---|---|---|
//! | [`Log`] | `ctx.admin.log` | every line the server prints, kept, numbered, with a level and a kind |
//! | [`Inbox`] | `ctx.admin.console` | a command typed somewhere else, run as the terminal runs it |
//! | [`players`] | | who is here and who has been: uuid, place, health, ping, address, rights |
//! | [`inventory`] | | one player's pack, by name, as names and counts |
//! | [`sample`] | | the counters behind the stats line, at one moment |
//! | [`Bans`] | `ctx.admin.bans` | the names refused at the door (`/ban`, `/unban`) |
//! | [`backups`] | | the copies `/backup` has made, and [`restore_pending`] |
//! | `settings::FIELDS` | `crate::settings` | every setting, its note and whether it can change live |
//!
//! ## The one rule a mod's half of this keeps
//!
//! **A mod has its own copies of this crate's statics** (`rustmod`, and
//! `docs/modding/rust-mods.md`): code from here, run by a mod, runs on the
//! host's data -- the `Context` it was handed -- but any `static` or
//! `thread_local!` it touches is the mod's empty one. So everything here that
//! a mod calls is a function of the `Context` alone and of `std`'s locks, and
//! everything that is *not* safe to run as the mod's copy -- a command, which
//! may save, and a save's picture is a thread-local (`stores::PICTURE`) --
//! is not called by the mod at all. It is handed to the [`Inbox`], and the
//! server's own task runs it. That is why the inbox exists rather than a
//! `run_command` a mod could call: `/save` from a mod's copy of the save
//! would take the mod's copy of the one-walk-at-a-time lock and write beside
//! the host's autosave, which is the bug `stores::WALKING` was written for.
//!
//! Rejected: **a `tokio` channel to the console task.** A mod may not touch
//! the runtime (its `Handle::current` is an empty copy too), and every way to
//! *wait* on a tokio channel is the runtime's. The inbox is a `std` mutex
//! around a queue, which a mod pushes onto with nothing of tokio's, and a
//! `Notify` the host waits on -- waking it is a call on the host's waker,
//! which is how `rustmod::send_to` already reaches a connection.
//!
//! Rejected: **capturing stdout.** Every line the server prints would come
//! for free, and there is no portable way to do it short of replacing the
//! process's file descriptor -- which an embedded server, whose stdout is the
//! game's, must never do. The lines are pushed where they are printed
//! instead ([`say!`](crate::say)), the way a logger would have been if the
//! server had grown one.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::Context;

/// Prints a line, and keeps it in the server's [`Log`].
///
/// `say!(ctx.admin.log, "[net] {name} connected")` is `println!` and a
/// push; `say!(err ctx.admin.log, ...)` is `eprintln!` and a push. The line
/// is formatted once.
#[macro_export]
macro_rules! say {
    (err $log:expr, $($arg:tt)*) => {{
        $log.say($crate::admin::Stream::Err, format!($($arg)*));
    }};
    ($log:expr, $($arg:tt)*) => {{
        $log.say($crate::admin::Stream::Out, format!($($arg)*));
    }};
}

/// Which of the two the line was printed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Out,
    Err,
}

/// How bad a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// What a line is about: what a panel colours and filters it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The server itself: start, stop, the banner.
    Server,
    Join,
    Leave,
    Chat,
    /// A player's `/command`.
    Command,
    /// The console's own commands and what they answered.
    Console,
    /// The door: passwords, device keys, operators.
    Auth,
    Anticheat,
    /// Saves, backups, the world on disk.
    World,
    /// Plugins and mods.
    Extension,
    /// The periodic `[stats]` line.
    Stats,
    /// Everything else, including the network's chatter.
    Other,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Server,
        Kind::Join,
        Kind::Leave,
        Kind::Chat,
        Kind::Command,
        Kind::Console,
        Kind::Auth,
        Kind::Anticheat,
        Kind::World,
        Kind::Extension,
        Kind::Stats,
        Kind::Other,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Server => "server",
            Kind::Join => "join",
            Kind::Leave => "leave",
            Kind::Chat => "chat",
            Kind::Command => "command",
            Kind::Console => "console",
            Kind::Auth => "auth",
            Kind::Anticheat => "anticheat",
            Kind::World => "world",
            Kind::Extension => "plugins/mods",
            Kind::Stats => "stats",
            Kind::Other => "other",
        }
    }
}

/// **A line's level and kind, from the line itself.**
///
/// Every line the server prints already starts with its subsystem in
/// brackets (`[chat]`, `[auth]`, `[world]`), so the tag *is* the kind and no
/// call site had to learn a new argument -- which is what let `say!` replace
/// `println!` line for line. Joins and leaves are both `[net]`, and are told
/// apart by the words the server has always used for them.
pub fn classify(stream: Stream, text: &str) -> (Level, Kind) {
    let tag = text
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .map(|(tag, _)| tag)
        .unwrap_or("");
    let kind = match tag {
        "chat" => Kind::Chat,
        "command" => Kind::Command,
        "console" => Kind::Console,
        "auth" | "forms" => Kind::Auth,
        "anticheat" => Kind::Anticheat,
        "world" | "players" | "backup" | "save" => Kind::World,
        "plugins" | "mods" | "rust mods" => Kind::Extension,
        // A plugin's own `log`, said as `[plugin:<name>]`.
        t if t.starts_with("plugin:") => Kind::Extension,
        "stats" => Kind::Stats,
        "servergui" => Kind::Extension,
        "server" | "settings" => Kind::Server,
        "net" if text.contains(" connected from ") => Kind::Join,
        "net" if text.contains(" disconnected after ") => Kind::Leave,
        _ => Kind::Other,
    };
    let lower = text.to_ascii_lowercase();
    let level = if stream == Stream::Err && !text.contains("WARNING") {
        Level::Error
    } else if text.contains("WARNING") || kind == Kind::Anticheat || lower.contains("refus") {
        Level::Warn
    } else if lower.contains(" failed") || lower.contains("could not") {
        Level::Error
    } else {
        Level::Info
    };
    (level, kind)
}

/// The colour a line is printed in on a terminal, as an ANSI code: errors
/// red and warnings yellow whatever they are about, then by kind -- joins
/// and leaves green, chat cyan, commands and the console's answers magenta.
/// `None` is the terminal's own colour.
pub fn colour_of(level: Level, kind: Kind) -> Option<&'static str> {
    match (level, kind) {
        (Level::Error, _) => Some("31"),
        (Level::Warn, _) => Some("33"),
        (_, Kind::Join | Kind::Leave) => Some("32"),
        (_, Kind::Chat) => Some("36"),
        (_, Kind::Command | Kind::Console) => Some("35"),
        _ => None,
    }
}

/// The escape that starts an ANSI code.
const ESC: char = '\u{1b}';

/// A line as it is printed: wrapped in its colour, or as it is when
/// `colour` is off or it has none.
pub fn paint(level: Level, kind: Kind, text: &str, colour: bool) -> std::borrow::Cow<'_, str> {
    match colour_of(level, kind) {
        Some(code) if colour => std::borrow::Cow::Owned(format!("{ESC}[{code}m{text}{ESC}[0m")),
        _ => std::borrow::Cow::Borrowed(text),
    }
}

/// **Whether to colour**, from the two facts that decide it: the stream is
/// a terminal, and `NO_COLOR` is not set to anything (no-color.org: present
/// and not empty means no colour). A file or a pipe never gets an escape
/// code -- a log read with `less` or searched with `grep` full of them is a
/// log nobody can read.
pub fn colour_wanted(is_terminal: bool, no_color: Option<&std::ffi::OsStr>) -> bool {
    is_terminal && no_color.is_none_or(|v| v.is_empty())
}

/// Whether this process colours `stream`, decided once: [`colour_wanted`],
/// and on Windows the console's own escape processing switched on, which a
/// console that is not Windows 10's refuses -- and then the answer is plain
/// text, never a screen of `←[31m`.
pub fn colours(stream: Stream) -> bool {
    use std::io::IsTerminal;
    static OUT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static ERR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let (cell, terminal) = match stream {
        Stream::Out => (&OUT, std::io::stdout().is_terminal()),
        Stream::Err => (&ERR, std::io::stderr().is_terminal()),
    };
    *cell.get_or_init(|| colour_wanted(terminal, std::env::var_os("NO_COLOR").as_deref()) && escapes_on(stream))
}

#[cfg(windows)]
fn escapes_on(stream: Stream) -> bool {
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> isize;
        fn GetConsoleMode(console: isize, mode: *mut u32) -> i32;
        fn SetConsoleMode(console: isize, mode: u32) -> i32;
    }
    let which = match stream {
        Stream::Out => STD_OUTPUT_HANDLE,
        Stream::Err => STD_ERROR_HANDLE,
    };
    // SAFETY: a handle of this process's own, and a mode read into a local
    // and written back with one more bit; a refusal is a `false`.
    unsafe {
        let handle = GetStdHandle(which);
        let mut mode = 0u32;
        handle != 0
            && handle != -1
            && GetConsoleMode(handle, &mut mode) != 0
            && (mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
                || SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0)
    }
}

/// Every other terminal the server runs in reads escape codes already.
#[cfg(not(windows))]
fn escapes_on(_: Stream) -> bool {
    true
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    /// Its number: one more than the line before, for as long as the server
    /// runs. What a reader keeps to ask for what came after.
    pub seq: u64,
    /// Seconds since the server started.
    pub secs: f64,
    pub level: Level,
    pub kind: Kind,
    pub text: String,
}

/// How many lines are kept. A busy server prints a few lines a second; this
/// is the last half hour or so of one, at a few hundred kilobytes.
pub const LOG_LINES: usize = 4000;

/// At this size the log file is moved aside to `.old` when the server starts.
pub const LOG_FILE_MAX_BYTES: u64 = 5 * 1024 * 1024;

/// The file a [`Log`] appends to, and whether its first failure has been
/// said in the window.
struct FileSink {
    file: File,
    warned: bool,
}

/// **The server's log, kept**: the last [`LOG_LINES`] lines it printed,
/// numbered, for anyone who asks.
///
/// Read by asking for every line from a number on ([`Log::since`]) rather
/// than by subscribing: a reader that is slow, or gone, costs the server
/// nothing -- there is no queue of its own to fill, and nothing to clean up
/// when a window is closed. A reader that fell more than the whole ring
/// behind sees the gap (the first line's `seq` is past what it asked for)
/// instead of the server holding lines for it.
pub struct Log {
    lines: Mutex<VecDeque<LogLine>>,
    next: AtomicU64,
    started: Instant,
    file: Mutex<Option<FileSink>>,
}

impl Default for Log {
    fn default() -> Self {
        Self {
            lines: Mutex::new(VecDeque::new()),
            next: AtomicU64::new(0),
            started: Instant::now(),
            file: Mutex::new(None),
        }
    }
}

impl Log {
    /// **Prints a line and keeps it**: what `say!` does. Coloured by what it
    /// is when the stream is a terminal that takes colour ([`colours`]),
    /// plain otherwise -- a log file or a pipe gets exactly the bytes it
    /// always got.
    pub fn say(&self, stream: Stream, text: String) {
        let (level, kind) = classify(stream, &text);
        let painted = paint(level, kind, &text, colours(stream));
        match stream {
            Stream::Out => println!("{painted}"),
            Stream::Err => eprintln!("{painted}"),
        }
        self.write_to_file(&text);
        self.keep(level, kind, text);
    }

    /// **Writes every line `say!` prints to `path` as well**, appended and
    /// flushed at once, so the last line before a crash is on disk.
    ///
    /// Asked for by the standalone binary alone
    /// (`RunOptions::also_logging_to`, called from `main.rs`): a test run
    /// or the game's embedded server leaves no file behind. It is a switch
    /// somebody turns on, not a guess at whether the process is a test.
    ///
    /// A file over [`LOG_FILE_MAX_BYTES`] is renamed to `path.old` first.
    /// Neither a file that will not open nor a write that fails takes the
    /// server down: one line says so in the window, and then the file is
    /// silent rather than complaining once per line.
    pub fn also_write_to(&self, path: impl AsRef<Path>) {
        let path = path.as_ref();
        match open_log_file(path) {
            Ok(mut file) => {
                // **When this run began, by the wall**: the lines under it
                // carry the time since the start, as the panel's do, and a
                // file that outlives the run needs one line that says which
                // evening that was. Seconds since 1970, because the server
                // has no calendar and a number a reader can convert beats a
                // date this got wrong.
                let unix = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_secs());
                let _ = writeln!(file, "---- server started, unix time {unix} ----");
                *self.file.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(FileSink { file, warned: false });
            }
            Err(e) => eprintln!("[log] could not open {}: {e}", path.display()),
        }
    }

    /// Appends one printed line to the file, if there is one. **A failure is
    /// said once and then swallowed**: a full disk would otherwise print a
    /// complaint for every line the server says, and reading the window is
    /// how an operator sees the one real error.
    fn write_to_file(&self, text: &str) {
        let mut file = self.file.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sink) = file.as_mut() else { return };
        // The time since the start in front, as the panel shows it: a line
        // nobody can place in the evening is half a record.
        let secs = self.started.elapsed().as_secs();
        let stamped = format!("{:02}:{:02}:{:02}  {text}", secs / 3600, secs / 60 % 60, secs % 60);
        if let Err(e) = writeln!(sink.file, "{stamped}").and_then(|()| sink.file.flush()) {
            if !sink.warned {
                sink.warned = true;
                eprintln!("[log] could not write the log file: {e}");
            }
        }
    }

    /// Keeps a line printed to `stream`, without printing it: for a line the
    /// terminal already shows (what was typed into it), or one that is for
    /// the log alone (the stats line, unless asked for).
    pub fn push(&self, stream: Stream, text: impl Into<String>) {
        let text = text.into();
        let (level, kind) = classify(stream, &text);
        self.keep(level, kind, text);
    }

    fn keep(&self, level: Level, kind: Kind, text: String) {
        let mut lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        // Numbered under the lock, so the ring is always in order of its
        // numbers -- `since` relies on it.
        let seq = self.next.fetch_add(1, Ordering::Relaxed);
        if lines.len() == LOG_LINES {
            lines.pop_front();
        }
        lines.push_back(LogLine { seq, secs: self.started.elapsed().as_secs_f64(), level, kind, text });
    }

    /// Every kept line numbered `cursor` or later, oldest first. Pass the
    /// last `seq` seen plus one; `0` is "everything kept".
    pub fn since(&self, cursor: u64) -> Vec<LogLine> {
        let lines = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        let first = lines.front().map_or(0, |l| l.seq);
        let skip = cursor.saturating_sub(first).min(lines.len() as u64) as usize;
        lines.iter().skip(skip).cloned().collect()
    }

    /// The number the next line will get.
    pub fn next_seq(&self) -> u64 {
        self.next.load(Ordering::Relaxed)
    }
}

/// Opens `path` for appending, first moving a file over the size limit aside
/// to `path.old`.
fn open_log_file(path: &Path) -> std::io::Result<File> {
    if let Ok(meta) = path.metadata() {
        if meta.len() > LOG_FILE_MAX_BYTES {
            let mut name = path.as_os_str().to_os_string();
            name.push(".old");
            let old = PathBuf::from(name);
            // Windows will not rename onto an existing file, and the
            // previous `.old` is exactly the one being replaced.
            let _ = std::fs::remove_file(&old);
            std::fs::rename(path, &old)?;
        }
    }
    OpenOptions::new().create(true).append(true).open(path)
}

// ------------------------------------------------------------- the console

/// A command handed in, and where its answer goes.
pub struct Ticket {
    answer: Arc<Mutex<Option<Vec<String>>>>,
}

impl Ticket {
    /// The lines the command answered with, once it has run.
    pub fn answer(&self) -> Option<Vec<String>> {
        self.answer.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

struct Asked {
    line: String,
    answer: Arc<Mutex<Option<Vec<String>>>>,
}

/// **Commands typed somewhere other than the terminal**, run as if they had
/// been typed into it: the console's permission, no caller, the answer
/// printed `[console] ...` and kept in the [`Log`].
///
/// Run by the server's own task (`drain`, spawned by `start`), never by
/// whoever handed the line in -- see the module's note on why a mod must not
/// run a command itself.
pub struct Inbox {
    queue: Mutex<VecDeque<Asked>>,
    wake: tokio::sync::Notify,
}

impl Default for Inbox {
    fn default() -> Self {
        Self { queue: Mutex::new(VecDeque::new()), wake: tokio::sync::Notify::new() }
    }
}

impl Inbox {
    /// Hands a line in. Returns at once; the answer is on the ticket when
    /// the server has run it.
    pub fn submit(&self, line: impl Into<String>) -> Ticket {
        let answer = Arc::new(Mutex::new(None));
        self.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push_back(Asked { line: line.into(), answer: Arc::clone(&answer) });
        // A permit is kept when nobody is waiting yet, so a line handed in
        // before the task's first wait is not left in the queue.
        self.wake.notify_one();
        Ticket { answer }
    }

    /// Lines waiting to be run.
    pub fn waiting(&self) -> usize {
        self.queue.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

/// Runs every line waiting in the inbox, as the terminal would have: the
/// line echoed, each answer printed `[console] ...`. What a test calls
/// instead of the task.
pub fn drain(ctx: &Arc<Context>) -> usize {
    let mut ran = 0;
    loop {
        // One at a time, and the lock let go before the command runs: a
        // command may be long (`/save`, `/backup`), and a line handed in
        // meanwhile must not wait for it to get into the queue.
        let Some(asked) = ctx.admin.console.queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else {
            return ran;
        };
        let line = asked.line.trim().to_string();
        if !line.is_empty() {
            ctx.admin.log.push(Stream::Out, format!("[console] > {line}"));
        }
        let said = if line.is_empty() {
            Vec::new()
        } else {
            crate::run_command(ctx, &line, crate::commands::Permission::Operator, None)
        };
        for reply in &said {
            crate::say!(ctx.admin.log, "[console] {reply}");
        }
        *asked.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(said);
        ran += 1;
    }
}

/// The server's half of the inbox: waits for a line and runs it, until the
/// server stops.
pub(crate) async fn inbox_loop(ctx: Arc<Context>) {
    loop {
        tokio::select! {
            _ = ctx.admin.console.wake.notified() => {}
            _ = ctx.shutdown_requested() => break,
        }
        drain(&ctx);
    }
}

/// The words a command line can start with, for completing one: every
/// command `/help` lists, without the slash.
pub fn command_words() -> Vec<&'static str> {
    let mut words: Vec<&'static str> = crate::commands::HELP_TEXT
        .iter()
        .filter_map(|line| line.trim_start_matches('/').split_whitespace().next())
        .collect();
    words.sort_unstable();
    words.dedup();
    words
}

// ------------------------------------------------------------- the server

/// Everything here that lives on the `Context`: one field there, so the
/// store ledger (`stores_tests`) says once why none of it is in a save.
#[derive(Default)]
pub struct Admin {
    pub log: Log,
    pub console: Inbox,
    pub bans: Mutex<Bans>,
    /// The last keepalive sent to everyone: its nonce and when it left,
    /// which is what a `Pong` is measured against (`pong`).
    ping: Mutex<Option<(u64, Instant)>>,
    /// The counters at the stats loop's last look, and when: what `/stats`
    /// measures its rates from (`stats_line`).
    pub(crate) stats_mark: Mutex<Option<(Instant, crate::Snapshotted)>>,
}

impl Admin {
    /// The keepalive with this nonce has just gone out.
    pub fn pinged(&self, nonce: u64) {
        *self.ping.lock().unwrap_or_else(|e| e.into_inner()) = Some((nonce, Instant::now()));
    }

    /// The round trip of a `Pong`, in milliseconds, if it answers the last
    /// keepalive. An answer to an older one is not measured: its clock was
    /// overwritten, and a guess would be a ping that jumps by a keepalive's
    /// interval for no reason a player could see.
    pub fn pong(&self, nonce: u64) -> Option<u32> {
        let ping = *self.ping.lock().unwrap_or_else(|e| e.into_inner());
        match ping {
            Some((sent, at)) if sent == nonce => Some(at.elapsed().as_millis().min(u32::MAX as u128) as u32),
            _ => None,
        }
    }

    /// Why this name may not come in, or `None`.
    pub fn banned(&self, username: &str) -> Option<String> {
        self.bans.lock().unwrap_or_else(|e| e.into_inner()).get(username).map(|b| b.reason.clone())
    }
}

/// A name refused at the door.
#[derive(Clone, Debug, PartialEq)]
pub struct Ban {
    pub username: String,
    pub reason: String,
}

/// **The names refused at the door**, and the file they are kept in:
/// `banned_players.txt` beside the server's settings, a name and a reason a
/// line.
///
/// Beside the settings and not in the world: a ban is the operator's rule for
/// their server, not a fact about one world, and a world copied to another
/// server should not bring its owner's grudges with it. Written the moment
/// it changes (by a `.tmp` and a rename) rather than with the autosave --
/// the one change an operator makes in a hurry is the one a crash must not
/// undo.
///
/// By name, not by address: the name is what an operator sees and what a
/// profile is filed under (`Uuid::of_name`), and an address is a household
/// or a whole carrier's worth of strangers.
#[derive(Default)]
pub struct Bans {
    path: Option<PathBuf>,
    /// By the name in lower case: names are matched without case at the
    /// door, as they are by `/kick` and `/op`.
    names: BTreeMap<String, Ban>,
}

/// Where the bans are kept, beside `server_settings.toml`.
pub const BANS_FILE: &str = "banned_players.txt";

impl Bans {
    /// The bans in `path`, and that file to write them to. A missing file is
    /// no bans.
    pub fn load(path: &Path) -> std::io::Result<Bans> {
        let mut bans = Bans { path: Some(path.to_path_buf()), names: BTreeMap::new() };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(bans),
            Err(e) => return Err(e),
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, reason) = line.split_once('\t').unwrap_or((line, ""));
            bans.names.insert(
                name.trim().to_lowercase(),
                Ban { username: name.trim().to_string(), reason: reason.trim().to_string() },
            );
        }
        Ok(bans)
    }

    pub fn get(&self, username: &str) -> Option<&Ban> {
        self.names.get(&username.to_lowercase())
    }

    pub fn list(&self) -> Vec<Ban> {
        self.names.values().cloned().collect()
    }

    /// Bans a name; `false` when it already was (the reason is updated).
    pub fn ban(&mut self, username: &str, reason: &str) -> std::io::Result<bool> {
        let new = self
            .names
            .insert(username.to_lowercase(), Ban { username: username.to_string(), reason: reason.to_string() })
            .is_none();
        self.write()?;
        Ok(new)
    }

    /// Lets a name in again; `false` when it was not banned.
    pub fn unban(&mut self, username: &str) -> std::io::Result<bool> {
        let was = self.names.remove(&username.to_lowercase()).is_some();
        if was {
            self.write()?;
        }
        Ok(was)
    }

    fn write(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut text = String::from("# Names refused at the door: name<TAB>reason. Edited by /ban and /unban.\n");
        for ban in self.names.values() {
            // A tab or a line break in a reason would split it into a
            // second name on the next read.
            let reason = ban.reason.replace(['\t', '\n', '\r'], " ");
            text.push_str(&format!("{}\t{}\n", ban.username, reason));
        }
        crate::stores::replace_synced(path, text.as_bytes())
    }
}

// ------------------------------------------------------------- the players

/// One player, online or remembered, as a panel lists them.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerRow {
    pub username: String,
    pub uuid: String,
    pub online: bool,
    /// The connection number, while online.
    pub id: Option<primitive_shared::protocol::PlayerId>,
    pub position: (f64, f64, f64),
    pub health: f32,
    /// The last keepalive's round trip, in milliseconds, while online and
    /// once one has been answered.
    pub ping_ms: Option<u32>,
    /// Where the connection comes from, while online.
    pub address: Option<String>,
    /// What the profile says. Believed only for a session that proved its
    /// name (`profile_says_operator`) -- see `proven`.
    pub operator: bool,
    /// This session typed a password or holds a device key. `false` offline.
    pub proven: bool,
    /// The name has a password, which `/op` asks for first.
    pub has_password: bool,
    pub banned: bool,
}

/// **Everyone online, then everyone who has been**, each once: the online
/// first in the order they joined, the rest by name.
pub fn players(ctx: &Context) -> Vec<PlayerRow> {
    use crate::logic::profiles::Uuid;
    let handles = ctx.registry.handles();
    let mut rows: Vec<PlayerRow> = handles
        .iter()
        .map(|h| {
            let (position, health) = {
                let state = h.state.lock().unwrap_or_else(|e| e.into_inner());
                (state.position, state.vitals.health())
            };
            let ping = h.rtt_ms.load(Ordering::Relaxed);
            PlayerRow {
                username: h.username.clone(),
                uuid: h.uuid.unwrap_or_else(|| Uuid::of_name(&h.username)).to_string(),
                online: true,
                id: Some(h.id),
                position,
                health,
                ping_ms: (ping != u32::MAX).then_some(ping),
                address: Some(h.addr.ip().to_string()),
                operator: false,
                proven: h.proven,
                has_password: false,
                banned: false,
            }
        })
        .collect();
    {
        let profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
        for row in &mut rows {
            row.operator = profiles.is_operator(Uuid::of_name(&row.username));
        }
        let mut offline: Vec<PlayerRow> = profiles
            .all()
            .into_iter()
            .filter(|p| !rows.iter().any(|r| r.username.eq_ignore_ascii_case(&p.username)))
            .map(|p| PlayerRow {
                username: p.username.clone(),
                uuid: p.uuid.to_string(),
                online: false,
                id: None,
                position: p.position,
                health: p.health,
                ping_ms: None,
                address: None,
                operator: p.operator,
                proven: false,
                has_password: false,
                banned: false,
            })
            .collect();
        offline.sort_by_key(|r| r.username.to_lowercase());
        rows.extend(offline);
    }
    // The credentials and the bans after the profiles' lock is let go: one
    // lock at a time, as `game` promises its callers.
    let bans = ctx.admin.bans.lock().unwrap_or_else(|e| e.into_inner());
    for row in &mut rows {
        row.has_password = ctx.credentials.has_password(&row.username);
        row.banned = bans.get(&row.username).is_some();
    }
    rows
}

/// One slot of a pack, for reading.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotRow {
    pub slot: usize,
    pub name: &'static str,
    pub count: u32,
    /// Wear taken, for a tool.
    pub damage: u32,
}

/// **A player's pack, by name**, as it is now: the connection's while they
/// are online, the profile's while not. `None` for a name never seen.
///
/// A copy, and only a copy: a panel shows it, and changing a pack goes
/// through a command like everything else that changes the world.
pub fn inventory(ctx: &Context, username: &str) -> Option<Vec<SlotRow>> {
    let rows = |slots: &[Option<primitive_shared::inventory::Stack>]| {
        slots
            .iter()
            .enumerate()
            .filter_map(|(slot, stack)| {
                stack.as_ref().map(|s| SlotRow {
                    slot,
                    name: primitive_shared::types::block_name(s.block),
                    count: s.count,
                    damage: s.damage,
                })
            })
            .collect::<Vec<_>>()
    };
    if let Some(handle) = ctx.registry.handles().into_iter().find(|h| h.username.eq_ignore_ascii_case(username)) {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        return Some(rows(state.inventory.slots()));
    }
    let profiles = ctx.profiles.lock().unwrap_or_else(|e| e.into_inner());
    profiles
        .get(crate::logic::profiles::Uuid::of_name(username))
        .map(|p| rows(p.inventory.slots()))
}

// ------------------------------------------------------------- the numbers

/// **The server's counters at one moment.** Running totals where the
/// server keeps totals (ticks, bytes), sizes where it keeps sizes; a
/// reader takes two and divides, which is how the stats line does it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    /// Seconds since the server started.
    pub secs: f64,
    pub ticks: u64,
    /// Microseconds spent inside ticks, summed (`Metrics::tick_busy_micros`).
    pub tick_busy_micros: u64,
    pub tick_overruns: u64,
    /// What one tick is given, in milliseconds.
    pub tick_budget_ms: f32,
    pub players: usize,
    pub loaded_chunks: usize,
    pub animals: usize,
    pub items: usize,
    pub arrows: usize,
    pub falling: usize,
    pub fires: usize,
    /// Each cell mechanic's queue (`"water"` among them), by name.
    pub queues: Vec<(&'static str, usize)>,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub messages_in: u64,
    pub chunks_sent: u64,
    /// The last save's pause, in microseconds.
    pub save_pause_us: u64,
}

/// The counters now. One lock at a time, each held for a length: cheap
/// enough to ask once a second.
pub fn sample(ctx: &Context) -> Sample {
    let m = &ctx.metrics;
    Sample {
        secs: ctx.started.elapsed().as_secs_f64(),
        ticks: m.ticks.load(Ordering::Relaxed),
        tick_busy_micros: m.tick_busy_micros.load(Ordering::Relaxed),
        tick_overruns: m.tick_overruns.load(Ordering::Relaxed),
        tick_budget_ms: ctx.settings.tick_duration().as_secs_f32() * 1000.0,
        players: ctx.registry.len(),
        loaded_chunks: ctx.world.stats().cached_chunks,
        animals: ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).len(),
        items: ctx.items.lock().unwrap_or_else(|e| e.into_inner()).len(),
        arrows: ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).len(),
        falling: ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).entity_count(),
        fires: ctx.fires.lock().unwrap_or_else(|e| e.into_inner()).len(),
        queues: ctx.mechanics.lock().unwrap_or_else(|e| e.into_inner()).pending(),
        bytes_in: m.bytes_in.load(Ordering::Relaxed),
        bytes_out: m.bytes_out.load(Ordering::Relaxed),
        messages_in: m.messages_in.load(Ordering::Relaxed),
        chunks_sent: m.chunks_sent.load(Ordering::Relaxed),
        save_pause_us: m.save_pause_us.load(Ordering::Relaxed),
    }
}

// ------------------------------------------------------------- backups

/// One copy of the world `/backup` made.
#[derive(Clone, Debug, PartialEq)]
pub struct BackupInfo {
    pub name: String,
    pub path: PathBuf,
    /// Seconds since the epoch, when it was finished.
    pub made: u64,
    pub bytes: u64,
}

/// Where a world's backups go: `<world>_backups` beside the world folder.
///
/// Beside it and not inside: a backup inside the world would be in the next
/// backup, and the one after that would hold both.
pub fn backup_root(world_dir: &Path) -> PathBuf {
    let name = world_dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "world".into());
    world_dir.with_file_name(format!("{name}_backups"))
}

/// The file that asks the next start to put a backup in the world's place.
const RESTORE_FILE: &str = "RESTORE_ON_NEXT_START";

/// What a backup is called when nobody named it: the moment, in UTC, to the
/// second, which sorts the way it reads.
pub fn backup_name_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Days to a civil date (Howard Hinnant's algorithm): a date in the name
    // a person can read, without a calendar crate for one line.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}_{:02}-{:02}-{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// A name a backup may have: something a folder can be called on every
/// system, and nothing that climbs out of the backups' folder.
pub fn valid_backup_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.')
}

/// Every finished backup of the world in `world_dir`, newest first. A copy
/// still being made (`*.partial`) is not one.
pub fn backups(world_dir: &Path) -> Vec<BackupInfo> {
    let root = backup_root(world_dir);
    let Ok(entries) = std::fs::read_dir(&root) else { return Vec::new() };
    let mut list: Vec<BackupInfo> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".partial") {
                return None;
            }
            let made = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            Some(BackupInfo { bytes: folder_bytes(&e.path()), path: e.path(), name, made })
        })
        .collect();
    list.sort_by(|a, b| b.made.cmp(&a.made).then(b.name.cmp(&a.name)));
    list
}

fn folder_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| match e.metadata() {
                    Ok(m) if m.is_dir() => folder_bytes(&e.path()),
                    Ok(m) => m.len(),
                    Err(_) => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

/// Copies a world folder's files, as they stand, into `into`: every file but
/// a save's half-written ones (`.tmp`, `.next`, `save.commit`), which are
/// not the world -- `stores::recover` finishes or forgets them at a start.
pub(crate) fn copy_world(from: &Path, into: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(into)?;
    let mut copied = 0;
    for entry in std::fs::read_dir(from)?.flatten() {
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text.ends_with(".tmp") || text.ends_with(".next") || text == "save.commit" {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            copied += copy_world(&path, &into.join(&name))?;
        } else {
            std::fs::copy(&path, into.join(&name))?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// **Asks the next start to put `name` in the world's place.**
///
/// Not now: the world is in use -- its stores are in memory and will be
/// written over whatever is put on the disk at the next autosave, and the
/// players in it would be standing in one world while the disk held
/// another. A restore needs the server stopped, and the choice was between
/// refusing (and leaving the operator to copy folders by hand with the
/// server down, which is how a world gets restored into the wrong folder)
/// and doing it at the next start, before anything reads the world. This is
/// the second, and [`restore_pending`] keeps the world it replaces as a
/// backup of its own, so the step cannot lose anything.
pub fn schedule_restore(world_dir: &Path, name: &str) -> Result<String, String> {
    if !valid_backup_name(name) {
        return Err(format!("'{name}' is not a backup's name"));
    }
    let root = backup_root(world_dir);
    if !root.join(name).is_dir() {
        return Err(format!("there is no backup called '{name}' in {}", root.display()));
    }
    std::fs::write(root.join(RESTORE_FILE), name).map_err(|e| e.to_string())?;
    Ok(format!(
        "the backup '{name}' will be put in place of {} at the next start; the world as it is then is kept as a backup of its own",
        world_dir.display()
    ))
}

/// **The restore asked for by [`schedule_restore`], done**, before anything
/// reads the world: the world folder moved aside into the backups as
/// `before-restore-<when>`, and the backup copied into its place. What it did,
/// a line a step, or nothing when nothing was asked.
pub fn restore_pending(world_dir: &Path) -> Vec<String> {
    let root = backup_root(world_dir);
    let marker = root.join(RESTORE_FILE);
    let Ok(name) = std::fs::read_to_string(&marker) else { return Vec::new() };
    let name = name.trim().to_string();
    // Gone first, whatever happens next: a restore that failed half way and
    // was asked for again at every start would be a server that can never
    // start on anything but a broken copy.
    let _ = std::fs::remove_file(&marker);
    let mut said = Vec::new();
    let from = root.join(&name);
    if !valid_backup_name(&name) || !from.is_dir() {
        said.push(format!("[backup] the restore of '{name}' was asked for and there is no such backup; the world is left as it was"));
        return said;
    }
    if world_dir.exists() {
        let aside = root.join(format!("before-restore-{}", backup_name_now()));
        if let Err(e) = std::fs::rename(world_dir, &aside) {
            said.push(format!("[backup] could not move {} aside ({e}); the world is left as it was", world_dir.display()));
            return said;
        }
        said.push(format!("[backup] the world before the restore is kept in {}", aside.display()));
    }
    match copy_world(&from, world_dir) {
        Ok(files) => said.push(format!("[backup] restored '{name}' ({files} file(s)) into {}", world_dir.display())),
        Err(e) => said.push(format!("[backup] the restore of '{name}' failed: {e}")),
    }
    said
}

#[cfg(test)]
#[path = "admin_tests.rs"]
mod tests;
