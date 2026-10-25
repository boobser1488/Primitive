//! Asking the operating system to run the sound before the compiler.
//!
//! ## The device thread, which cpal meant to raise and did not
//!
//! cpal 0.15's WASAPI backend calls `SetThreadPriority` on its callback
//! thread with `HANDLE(GetCurrentThreadId())` -- a thread *id* passed
//! where a thread *handle* belongs. The call fails, the error is thrown
//! away, and the thread that has to answer the sound card every ten
//! milliseconds runs at the same priority as every `rustc` on the
//! machine. It reads back as priority 0 (normal) from inside the
//! callback. So the callback raises itself, once, on its first call:
//! MMCSS "Pro Audio", the class Windows keeps for exactly this, and
//! time-critical on top for a system where the MMCSS service is off.
//!
//! This is the change that mattered most. On the owner's four cores, a
//! debug build, thirty seconds beside four busy threads
//! (the game's `glitch::the_device_on_this_machine`):
//!
//! ```text
//!   composer in the callback, thread as cpal left it   44 underruns/min
//!   composer on its own thread, thread as cpal left it 12
//!   composer in the callback, thread raised             0
//!   composer on its own thread, thread raised           0
//! ```
//!
//! and idle, 9 to 18 a minute before against none after.
//!
//! ## The composer's thread
//!
//! Above normal and no more. It has a second and a half of headroom
//! (see `ahead`), so it needs to beat a compiler over a second, not
//! over a millisecond; time-critical would let a debug build of the
//! composer take a core away from the game's own frame.
//!
//! ## Android
//!
//! Nothing, on purpose. The oboe callback is already on a thread the
//! system runs at audio priority, and the composer's headroom is the
//! same second and a half there. Lowering a thread's nice value on a
//! phone takes it from the render thread the frame rate lives on, for a
//! guarantee the ring already gives.

/// What the device callback's thread ended up at, for the record: the
/// Windows priority number (15 is time-critical, 0 normal), or `None`
/// where nothing was asked.
pub fn raise_for_device() -> Option<i32> {
    #[cfg(windows)]
    {
        Some(win::raise(win::TIME_CRITICAL, true))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// See the module note.
pub fn raise_for_music() {
    #[cfg(windows)]
    {
        win::raise(win::ABOVE_NORMAL, false);
    }
}

/// The calling thread's priority, as Windows numbers it -- what a device
/// bench prints to show the raise took.
#[cfg(windows)]
pub fn current() -> i32 {
    win::current()
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub const TIME_CRITICAL: i32 = 15;
    pub const ABOVE_NORMAL: i32 = 1;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
        fn GetThreadPriority(thread: *mut c_void) -> i32;
    }

    #[link(name = "avrt")]
    extern "system" {
        fn AvSetMmThreadCharacteristicsW(task: *const u16, index: *mut u32) -> *mut c_void;
    }

    /// "Pro Audio", NUL-terminated UTF-16, spelled out so that the
    /// callback that asks for it does not allocate to do so.
    const PRO_AUDIO: [u16; 10] = [
        b'P' as u16, b'r' as u16, b'o' as u16, b' ' as u16, b'A' as u16,
        b'u' as u16, b'd' as u16, b'i' as u16, b'o' as u16, 0,
    ];

    /// Raises the calling thread and reads back what it got.
    ///
    /// `GetCurrentThread` is a pseudo-handle that always means "this
    /// thread" and needs no closing -- the handle cpal should have used.
    pub fn raise(priority: i32, multimedia: bool) -> i32 {
        // SAFETY: both calls take the calling thread's pseudo-handle and
        // plain integers; the task name is a NUL-terminated UTF-16 string
        // that outlives the call. The MMCSS handle is deliberately never
        // reverted: the thread is the device's and ends with the stream.
        unsafe {
            if multimedia {
                let mut index = 0u32;
                AvSetMmThreadCharacteristicsW(PRO_AUDIO.as_ptr(), &mut index);
            }
            SetThreadPriority(GetCurrentThread(), priority);
            GetThreadPriority(GetCurrentThread())
        }
    }

    pub fn current() -> i32 {
        // SAFETY: as above.
        unsafe { GetThreadPriority(GetCurrentThread()) }
    }
}
