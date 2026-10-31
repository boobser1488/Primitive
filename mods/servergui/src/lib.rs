//! **ServerGui+**: the whole server in a window, for the person sitting at
//! the server's machine.
//!
//! A server-side Rust mod (`docs/modding/rust-mods.md`). Off unless its own
//! config says otherwise (`servergui.toml` beside the library, see
//! `README.md`), and quiet -- one line, then nothing -- on a machine with no
//! display. It opens no port and listens on nothing: everything it can do,
//! it does in the process it was loaded into, with the console's rights.
//!
//! ## How it is put together
//!
//! ```text
//!  server (tokio)                         the window's own thread
//!  ─────────────────                      ───────────────────────
//!  tick ──on_tick──▶ hooks::tick ──spawn──▶ window::run (eframe/winit)
//!                                            │ every frame: Panel::refresh
//!  admin::Log ◀───────── log_since ──────────┤   (reads, each lock held
//!  admin::players / sample / inventory ◀─────┤    for one call, never a frame)
//!  admin::Inbox ◀──────── submit ────────────┘ every action is a console line
//!     │ (the server's own task runs it: `admin::drain`)
//!  shutdown ──on_stop──▶ hooks::stop ── close, wait ──▶ window gone
//! ```
//!
//! * [`source::Source`] is everything the panel asks of the server, in one
//!   trait: the real one is the server's `Context`, a test's is canned.
//! * [`panel`] is all the panel *knows* -- the log it has read, the filters,
//!   the line being typed and its history, the settings being edited, the
//!   graphs' points -- with no egui in it, so every rule is tested headless.
//! * [`ui`] draws a [`panel::Panel`] with egui and turns clicks into the
//!   panel's methods. Nothing is decided there.
//! * [`window`] is the thread, the preflight that keeps a headless machine
//!   quiet, and eframe.
//!
//! **Every action is a console line** (`/kick`, `/op`, `/backup`, `/events`),
//! handed to `admin::Inbox` and run by the server exactly as if it had been
//! typed into its terminal. That is the panel's whole security model and its
//! whole correctness argument: it can do nothing the console cannot, and
//! whatever the console refuses -- an `/op` for a name with no password --
//! it refuses here too, in the same words.

pub mod hooks;
pub mod memory;
pub mod panel;
pub mod source;
pub mod ui;
pub mod window;

primitive_server::rust_mod! {
    side: Server,
    server: hooks::server,
}

#[cfg(test)]
mod tests;
