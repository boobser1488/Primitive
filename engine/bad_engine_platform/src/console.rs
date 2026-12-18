//! The text window beside the game, on Windows -- and the copy of what the
//! game prints that its developer console reads.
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
//! ## The copy ([`mirror`])
//!
//! The game's developer console shows the game's log -- the `[F3]` and
//! `[opt]` lines, the server's `[season]` -- and that log is whatever is
//! printed, by the client, by the server running inside it and by the
//! standard library's panic message. So the copy is taken where all of
//! them meet: the process's standard output and error are pointed into a
//! pipe, and a thread reads the pipe, writes every byte on to wherever it
//! was going before, and hands each finished line to the game.
//!
//! Rejected: shadowing `println!` in the client crate. It catches the
//! client's own lines and none of the server's, which are half of what a
//! developer reads in singleplayer.
//!
//! Everywhere but Windows the window is nothing -- a terminal is the
//! user's own, and a phone's output goes to logcat -- and the copy is the
//! same pipe through `dup2` on a desktop Unix, and nothing on a phone,
//! which has no developer console.

/// Where each copied line is handed: a plain function, because the reader
/// thread outlives every frame and a closure over the game's state would be
/// a lifetime nobody can name.
pub type Sink = fn(&str);

#[cfg(windows)]
mod win {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

    #[link(name = "kernel32")]
    extern "system" {
        fn AllocConsole() -> i32;
        fn FreeConsole() -> i32;
        fn GetStdHandle(which: u32) -> isize;
        fn SetStdHandle(which: u32, handle: isize) -> i32;
        fn GetFileType(handle: isize) -> u32;
        fn CreatePipe(read: *mut isize, write: *mut isize, attributes: *const core::ffi::c_void, size: u32) -> i32;
        fn ReadFile(
            handle: isize,
            buffer: *mut u8,
            length: u32,
            read: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
        fn WriteFile(
            handle: isize,
            buffer: *const u8,
            length: u32,
            written: *mut u32,
            overlapped: *mut core::ffi::c_void,
        ) -> i32;
        fn WriteConsoleW(
            handle: isize,
            buffer: *const u16,
            length: u32,
            written: *mut u32,
            reserved: *mut core::ffi::c_void,
        ) -> i32;
    }

    /// `STD_OUTPUT_HANDLE` and `STD_ERROR_HANDLE`, which the headers spell
    /// as `(DWORD)-11` and `(DWORD)-12`.
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const FILE_TYPE_DISK: u32 = 1;
    const FILE_TYPE_CHAR: u32 = 2;
    const FILE_TYPE_PIPE: u32 = 3;

    /// Whether the window open now is one this module opened, so that
    /// switching the setting off closes ours and nobody else's.
    static OURS: AtomicBool = AtomicBool::new(false);

    /// Where the copy sends output and error on to: the handles they had
    /// before the pipes took their place, or a window opened since. Zero is
    /// nowhere.
    static ONWARD_OUT: AtomicIsize = AtomicIsize::new(0);
    static ONWARD_ERR: AtomicIsize = AtomicIsize::new(0);
    /// The pipes' writing ends, which are the process's standard handles
    /// while the copy is on.
    static PIPE_OUT: AtomicIsize = AtomicIsize::new(0);
    static PIPE_ERR: AtomicIsize = AtomicIsize::new(0);

    fn mirrored() -> bool {
        PIPE_OUT.load(Ordering::Relaxed) != 0
    }

    /// Whether standard output already goes to a file or a pipe.
    ///
    /// A console handle (`FILE_TYPE_CHAR`) does not count: a window
    /// program can be handed one by the `cmd` that started it and still not
    /// be attached to that console, so writing to it would go nowhere.
    ///
    /// **Asked of the handle the copy writes on to, while the copy is on**:
    /// the process's own standard output is the copy's pipe then, and a
    /// pipe would say "sent somewhere" and never let the window open.
    fn redirected() -> bool {
        let handle = if mirrored() {
            ONWARD_OUT.load(Ordering::Relaxed)
        } else {
            // SAFETY: a plain query on this process's own handle table.
            unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }
        };
        // SAFETY: a plain query; a null or invalid handle answers
        // FILE_TYPE_UNKNOWN.
        let kind = unsafe { GetFileType(handle) };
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
                // The copy's pipes are still the standard handles; what
                // they were sending on to has gone.
                ONWARD_OUT.store(0, Ordering::Relaxed);
                ONWARD_ERR.store(0, Ordering::Relaxed);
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
            if mirrored() {
                // ...which would take the standard handles away from the
                // copy. The window becomes where the copy sends on to, and
                // the pipes are put back in front of it.
                // SAFETY: plain handle-table reads and writes on handles
                // this process owns.
                unsafe {
                    ONWARD_OUT.store(GetStdHandle(STD_OUTPUT_HANDLE), Ordering::Relaxed);
                    ONWARD_ERR.store(GetStdHandle(STD_ERROR_HANDLE), Ordering::Relaxed);
                    SetStdHandle(STD_OUTPUT_HANDLE, PIPE_OUT.load(Ordering::Relaxed));
                    SetStdHandle(STD_ERROR_HANDLE, PIPE_ERR.load(Ordering::Relaxed));
                }
            }
        }
    }

    /// Writes `bytes` on to `handle`: a console as UTF-16, because a
    /// console handed UTF-8 through `WriteFile` writes Cyrillic as
    /// whatever its code page makes of the bytes; anything else as it is.
    fn send_on(handle: isize, bytes: &[u8]) {
        if handle == 0 || handle == -1 {
            return;
        }
        // SAFETY: `handle` was a standard handle of this process; a stale
        // one makes the call fail, which is ignored -- the copy is the
        // point, the onward write is a courtesy.
        unsafe {
            let mut written = 0u32;
            if GetFileType(handle) == FILE_TYPE_CHAR {
                let wide: Vec<u16> = String::from_utf8_lossy(bytes).encode_utf16().collect();
                WriteConsoleW(handle, wide.as_ptr(), wide.len() as u32, &mut written, std::ptr::null_mut());
            } else {
                WriteFile(handle, bytes.as_ptr(), bytes.len() as u32, &mut written, std::ptr::null_mut());
            }
        }
    }

    fn tee(which: u32, pipe_slot: &'static AtomicIsize, onward: &'static AtomicIsize, sink: super::Sink) -> bool {
        let (mut read, mut write) = (0isize, 0isize);
        // SAFETY: two out-parameters for the pipe's ends; default security
        // and buffer size.
        if unsafe { CreatePipe(&mut read, &mut write, std::ptr::null(), 0) } == 0 {
            return false;
        }
        // SAFETY: plain handle-table reads and writes.
        unsafe {
            onward.store(GetStdHandle(which), Ordering::Relaxed);
            pipe_slot.store(write, Ordering::Relaxed);
            SetStdHandle(which, write);
        }
        std::thread::Builder::new()
            .name("console-copy".into())
            .spawn(move || {
                let mut buffer = [0u8; 4096];
                let mut line = Vec::new();
                loop {
                    let mut got = 0u32;
                    // SAFETY: reads into a buffer of the length given.
                    let ok = unsafe {
                        ReadFile(read, buffer.as_mut_ptr(), buffer.len() as u32, &mut got, std::ptr::null_mut())
                    };
                    if ok == 0 || got == 0 {
                        return;
                    }
                    let bytes = &buffer[..got as usize];
                    send_on(onward.load(Ordering::Relaxed), bytes);
                    super::split_lines(&mut line, bytes, sink);
                }
            })
            .is_ok()
    }

    pub fn mirror(sink: super::Sink) -> bool {
        if mirrored() {
            return true;
        }
        tee(STD_OUTPUT_HANDLE, &PIPE_OUT, &ONWARD_OUT, sink) && tee(STD_ERROR_HANDLE, &PIPE_ERR, &ONWARD_ERR, sink)
    }
}

#[cfg(all(unix, not(target_os = "android")))]
mod unix {
    use std::sync::atomic::{AtomicBool, Ordering};

    static ON: AtomicBool = AtomicBool::new(false);

    fn tee(fd: i32, sink: super::Sink) -> bool {
        let mut ends = [0i32; 2];
        // SAFETY: `pipe` fills the two ends; `dup` keeps where `fd` went so
        // the copy can send on to it; `dup2` puts the pipe in `fd`'s place.
        let onward = unsafe {
            if libc::pipe(ends.as_mut_ptr()) != 0 {
                return false;
            }
            let onward = libc::dup(fd);
            if libc::dup2(ends[1], fd) < 0 {
                return false;
            }
            onward
        };
        let read = ends[0];
        std::thread::Builder::new()
            .name("console-copy".into())
            .spawn(move || {
                let mut buffer = [0u8; 4096];
                let mut line = Vec::new();
                loop {
                    // SAFETY: reads into a buffer of the length given.
                    let got = unsafe { libc::read(read, buffer.as_mut_ptr().cast(), buffer.len()) };
                    if got <= 0 {
                        return;
                    }
                    let bytes = &buffer[..got as usize];
                    if onward >= 0 {
                        // SAFETY: writes the bytes just read on to the
                        // descriptor `fd` had; a failure is ignored.
                        unsafe { libc::write(onward, bytes.as_ptr().cast(), bytes.len()) };
                    }
                    super::split_lines(&mut line, bytes, sink);
                }
            })
            .is_ok()
    }

    pub fn mirror(sink: super::Sink) -> bool {
        if ON.swap(true, Ordering::Relaxed) {
            return true;
        }
        tee(1, sink) && tee(2, sink)
    }
}

/// Hands every finished line in `bytes` to `sink`, keeping an unfinished
/// one in `line` for the next read. A carriage return is dropped: Windows
/// ends a line with two characters, and the console draws one. Not on a
/// phone, which copies nothing (its output already goes to logcat).
#[cfg(any(windows, all(unix, not(target_os = "android")), test))]
fn split_lines(line: &mut Vec<u8>, bytes: &[u8], sink: Sink) {
    for &byte in bytes {
        match byte {
            b'\n' => {
                sink(&String::from_utf8_lossy(line));
                line.clear();
            }
            b'\r' => {}
            // A line that never ends is cut, rather than growing for ever.
            _ if line.len() >= 8192 => {
                sink(&String::from_utf8_lossy(line));
                line.clear();
                line.push(byte);
            }
            _ => line.push(byte),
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

/// Copies every line the process prints, to standard output or standard
/// error, into `sink` -- while still sending it wherever it was going.
///
/// Once per process; later calls are nothing. Answers whether the copy is
/// on: false on a phone, and false where the system refused a pipe, in
/// which case the developer console shows its own lines and nothing else.
pub fn mirror(sink: Sink) -> bool {
    #[cfg(windows)]
    {
        win::mirror(sink)
    }
    #[cfg(all(unix, not(target_os = "android")))]
    {
        unix::mirror(sink)
    }
    #[cfg(not(any(windows, all(unix, not(target_os = "android")))))]
    {
        let _ = sink;
        false
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn keep(line: &str) {
        SEEN.lock().unwrap().push(line.to_owned());
    }

    #[test]
    fn a_line_split_across_two_reads_arrives_whole_and_without_its_carriage_return() {
        let mut line = Vec::new();
        super::split_lines(&mut line, b"[F3] fps=6", keep);
        super::split_lines(&mut line, "0 \u{0451}\r\nsecond".as_bytes(), keep);
        assert_eq!(*SEEN.lock().unwrap(), vec!["[F3] fps=60 \u{0451}".to_string()]);
        assert_eq!(line, b"second");
    }
}
