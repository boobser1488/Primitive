//! The system clipboard, as far as the game needs one: a line of text in,
//! a line of text out.
//!
//! ## Why it is here and why it is this small
//!
//! The chat box wanted Ctrl+C, Ctrl+X and Ctrl+V, and winit 0.29 has no
//! clipboard at all. The three ways to get one were:
//!
//! * **A crate** (`arboard`, `copypasta`). Each brings an X11 and a
//!   Wayland stack of its own on Linux and a JNI bridge on Android, for
//!   two functions -- and the client already keeps its dependency list
//!   short on purpose (see `Cargo.toml`'s notes on winit and Rhai).
//! * **The window's own clipboard**, through the backend. There is none
//!   to reach: winit does not wrap it.
//! * **The operating system, directly, on the platform people play on**,
//!   and the game's own copy everywhere else. That is this file. Windows
//!   is four calls into `user32`, which every Windows build already
//!   links through winit. Elsewhere -- Linux, macOS, a phone -- copy and
//!   paste work *within* the game, which is the case the chat was asked
//!   for (fixing a mistyped command, saying a coordinate twice), and a
//!   phone's own keyboard already pastes from the system through the
//!   input method, which is the copy of the line it owns (see
//!   `Window::ime_owns_text`).
//!
//! It is the platform layer's because it is a thing the *platform* holds,
//! and the rule in CLAUDE.md is that the game does not reach past
//! `platform` for one of those.

/// What is on the clipboard as text, if there is any.
pub fn text() -> Option<String> {
    #[cfg(windows)]
    if let Some(result) = windows::text() {
        return result;
    }
    local().lock().ok().and_then(|held| held.clone())
}

/// Puts `text` on the clipboard.
///
/// Also kept in the game's own copy, so a paste on a platform that has
/// no system clipboard here -- or one that refused to open, which
/// Windows does while another program holds it -- still gives back what
/// was copied.
pub fn set_text(text: &str) {
    #[cfg(windows)]
    windows::set_text(text);
    if let Ok(mut held) = local().lock() {
        *held = Some(text.to_string());
    }
}

fn local() -> &'static std::sync::Mutex<Option<String>> {
    static HELD: std::sync::OnceLock<std::sync::Mutex<Option<String>>> = std::sync::OnceLock::new();
    HELD.get_or_init(|| std::sync::Mutex::new(None))
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    type Handle = *mut c_void;
    /// UTF-16, which is the only format that carries `щ` both ways.
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(owner: Handle) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> Handle;
        fn SetClipboardData(format: u32, memory: Handle) -> Handle;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
        fn GlobalLock(memory: Handle) -> *mut c_void;
        fn GlobalUnlock(memory: Handle) -> i32;
        fn GlobalFree(memory: Handle) -> Handle;
    }

    // An opened clipboard with no text is a successful empty result,
    // not a reason to paste the game's last copy.
    pub fn text() -> Option<Option<String>> {
        // SAFETY: the clipboard is opened and closed on every path, the
        // handle it gives back is only read between `GlobalLock` and
        // `GlobalUnlock`, and the read stops at the terminating zero the
        // format promises.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return None;
            }
            let data = GetClipboardData(CF_UNICODETEXT);
            let mut text = None;
            if !data.is_null() {
                let wide = GlobalLock(data) as *const u16;
                if !wide.is_null() {
                    let mut len = 0;
                    while *wide.add(len) != 0 {
                        len += 1;
                    }
                    text = Some(String::from_utf16_lossy(std::slice::from_raw_parts(wide, len)));
                    GlobalUnlock(data);
                }
            }
            CloseClipboard();
            Some(text)
        }
    }

    pub fn set_text(text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: the block is allocated at the size written into it, and
        // once `SetClipboardData` accepts it the system owns it -- it is
        // freed here only when that call refused it.
        unsafe {
            if OpenClipboard(null_mut()) == 0 {
                return;
            }
            EmptyClipboard();
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            if !memory.is_null() {
                let into = GlobalLock(memory) as *mut u16;
                if into.is_null() {
                    GlobalFree(memory);
                } else {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), into, wide.len());
                    GlobalUnlock(memory);
                    if SetClipboardData(CF_UNICODETEXT, memory).is_null() {
                        GlobalFree(memory);
                    }
                }
            }
            CloseClipboard();
        }
    }
}
