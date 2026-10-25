//! The text window beside the game, on Windows.
//!
//! **The program is a window program now** (`windows_subsystem` in
//! `main.rs`), and the console is something a setting opens
//! (`ClientSettings::console`). It used to be a console program, so
//! Windows gave every launch a black window of log lines before the game
//! window appeared -- which a player took for a broken install, or closed,
//! and closing a console closes everything attached to it, the game and an
//! unsaved world included.
//!
//! Rejected: keeping the console program and hiding its window at startup
//! (`ShowWindow(GetConsoleWindow(), SW_HIDE)`). The window still flashes up
//! before the first line of `main` runs, and a game started from a terminal
//! would hide the terminal it was started from.
//!
//! **Output that was sent somewhere is never touched.** A file or a pipe
//! handed to the program (`> log 2>&1`, `| grep '^\[F3\]'`) is how every
//! measurement reads the game, and a window program receives those handles
//! exactly as a console program did. Only when there is nowhere for the
//! text to go does the setting decide whether a window is opened for it.
//!
//! Everywhere but Windows this is nothing: a terminal is the user's own,
//! and a phone's output goes to logcat.

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, Ordering};

    #[link(name = "kernel32")]
    extern "system" {
        fn AllocConsole() -> i32;
        fn FreeConsole() -> i32;
        fn GetStdHandle(which: u32) -> isize;
        fn GetFileType(handle: isize) -> u32;
    }

    /// `STD_OUTPUT_HANDLE`, which the headers spell as `(DWORD)-11`.
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const FILE_TYPE_DISK: u32 = 1;
    const FILE_TYPE_PIPE: u32 = 3;

    /// Whether the window open now is one this module opened, so that
    /// switching the setting off closes ours and nobody else's.
    static OURS: AtomicBool = AtomicBool::new(false);

    /// Whether standard output already goes to a file or a pipe.
    ///
    /// A console handle (`FILE_TYPE_CHAR`) does not count: a window
    /// program can be handed one by the `cmd` that started it and still not
    /// be attached to that console, so writing to it would go nowhere.
    fn redirected() -> bool {
        // SAFETY: both are plain queries on this process's own handle
        // table; a null or invalid handle answers FILE_TYPE_UNKNOWN.
        let kind = unsafe { GetFileType(GetStdHandle(STD_OUTPUT_HANDLE)) };
        kind == FILE_TYPE_DISK || kind == FILE_TYPE_PIPE
    }

    pub fn show(wanted: bool) {
        if OURS.load(Ordering::Relaxed) {
            if !wanted {
                // SAFETY: detaches this process from the console it
                // allocated; the standard handles go back to none, which
                // Rust's `println!` treats as a quiet sink.
                unsafe { FreeConsole() };
                OURS.store(false, Ordering::Relaxed);
            }
            return;
        }
        if !wanted || redirected() {
            return;
        }
        // SAFETY: fails harmlessly if a console is already attached.
        // `AllocConsole` also points the standard handles at the new
        // window, and Rust's standard output asks for its handle at every
        // write, so what is printed from here on lands in it.
        if unsafe { AllocConsole() } != 0 {
            OURS.store(true, Ordering::Relaxed);
        }
    }
}

/// Opens the text window if `wanted` and the output has nowhere else to
/// go, or closes the one this opened if not. Called at startup and every
/// time the settings are saved, so the row in the settings works at once.
pub fn show(wanted: bool) {
    #[cfg(windows)]
    win::show(wanted);
    #[cfg(not(windows))]
    let _ = wanted;
}
