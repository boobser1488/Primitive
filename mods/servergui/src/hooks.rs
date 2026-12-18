//! The mod's two hooks: the first tick opens the window, the stop closes it.
//!
//! **Opened on the first tick, not when the mod is loaded**, because the
//! registrar is handed out before the server has a `Context` -- a mod's
//! `server` entry runs inside `ServerHooks::build`, while the context is
//! being made. The first tick is the first moment there is a server to show.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use primitive_server::rustmod::ServerRegistrar;
use primitive_server::Context;

use crate::window::{self, Opened};

/// Whether this process has already tried. **One window a process**: winit
/// will make one event loop in a process and never a second, so a window
/// closed by hand stays closed until the server restarts, and a second
/// server in the same process (a test's) never opens one.
static TRIED: AtomicBool = AtomicBool::new(false);

/// The window, while it is open: what `stop` closes.
static OPEN: Mutex<Option<Opened>> = Mutex::new(None);

pub fn server(registrar: &mut ServerRegistrar) {
    registrar.on_tick(tick);
    registrar.on_stop(stop);
}

/// Every tick; does something on the first only. One atomic swap a tick
/// after that -- the cost of the mod to a server that has it loaded.
fn tick(ctx: &Arc<Context>, _tick: u64) {
    if TRIED.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Some(opened) = start(ctx) {
        *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(opened);
    }
}

fn stop(ctx: &Arc<Context>) {
    let opened = OPEN.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(opened) = opened {
        if !opened.close(std::time::Duration::from_secs(3)) {
            say(ctx, "[servergui] the window did not close in three seconds; the server stops without it");
        }
    }
}

/// The mod's config: `servergui.toml` in its own folder under `mod_dir`.
pub fn config_path(ctx: &Context) -> PathBuf {
    Path::new(&ctx.settings.mod_dir).join("servergui").join(CONFIG_FILE)
}

pub const CONFIG_FILE: &str = "servergui.toml";

/// What a new config file says. **Off**: the panel hands whoever sits at
/// the machine the whole server, and that is to be a decision somebody
/// made, not a library that happened to be copied with the others.
pub const DEFAULT_CONFIG: &str = "\
# ServerGui+: a window with the whole server in it -- console, settings,
# players, graphs, plugins, backups, editors -- for whoever sits at this
# machine. It opens no network port and is reachable from nowhere else;
# it has the console's rights. Set to true and restart the server.
enabled = false
";

/// Whether the config turns the panel on. A missing file is written with
/// the panel off, and said once, so the person who installed the library
/// learns where the switch is.
pub fn enabled(path: &Path) -> Result<bool, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let table: toml::Table = text.parse().map_err(|e: toml::de::Error| format!("{}: {}", path.display(), e.message()))?;
            match table.get("enabled") {
                Some(toml::Value::Boolean(on)) => Ok(*on),
                None => Ok(false),
                Some(other) => Err(format!("{}: enabled = {other} is not true or false", path.display())),
            }
        }
        Err(_) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, DEFAULT_CONFIG);
            Ok(false)
        }
    }
}

/// Reads the switch and, if it is on, opens the window. Every way this ends
/// without a window is one line in the log and nothing else.
pub fn start(ctx: &Arc<Context>) -> Option<Opened> {
    let path = config_path(ctx);
    match enabled(&path) {
        Ok(true) => {}
        Ok(false) => {
            say(ctx, &format!("[servergui] off -- set enabled = true in {} to open the panel", path.display()));
            return None;
        }
        Err(why) => {
            say(ctx, &format!("[servergui] off -- {why}"));
            return None;
        }
    }
    match window::open(Arc::clone(ctx)) {
        Ok(opened) => {
            say(ctx, "[servergui] the panel is open, for whoever sits at this machine");
            Some(opened)
        }
        Err(why) => {
            say(ctx, &format!("[servergui] no window: {why}; the server runs as it would without it"));
            None
        }
    }
}

/// A line on stdout and in the server's log, as the server says its own.
pub fn say(ctx: &Context, line: &str) {
    primitive_server::say!(ctx.admin.log, "{line}");
}
