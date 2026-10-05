//! The desktop program.
//!
//! Three lines, and that is the whole of it. The game is a library --
//! see `lib.rs` -- because Android does not run programs: it loads a
//! shared object into a process the system already started and calls
//! `android_main` inside it. Rather than keep two arrangements of the
//! same code, there is one library and two thin ways in, and this is
//! the one a desktop uses.

// **A window program, not a console program**: no black window of log
// lines opens beside the game. The console is a setting now -- see
// `platform::console` for why, and for why a pipe or a file still gets
// every line.
#![windows_subsystem = "windows"]

fn main() -> std::process::ExitCode {
    primitive::desktop_main()
}
