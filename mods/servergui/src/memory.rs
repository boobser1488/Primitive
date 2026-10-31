//! How much memory the process holds, where the system will say cheaply.
//!
//! The server does not count its own memory and should not: an allocator
//! that counted would cost every allocation. The system already knows the
//! resident size; asking it is one call a second. Linux reads
//! `/proc/self/statm`; Windows asks `K32GetProcessMemoryInfo`, which
//! kernel32 exports itself -- no crate for one function.

/// The process's resident memory in bytes, or `None` where it is not
/// measured.
pub fn resident_bytes() -> Option<u64> {
    imp::resident_bytes()
}

#[cfg(windows)]
mod imp {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }

    pub fn resident_bytes() -> Option<u64> {
        let mut counters = Counters {
            cb: std::mem::size_of::<Counters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        // SAFETY: the pseudo-handle of this process, and a struct of the
        // size it is told.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
        (ok != 0).then_some(counters.working_set_size as u64)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn resident_bytes() -> Option<u64> {
        let text = std::fs::read_to_string("/proc/self/statm").ok()?;
        let pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;
        // A page is four kilobytes on every machine this server runs on;
        // asking `sysconf` would be the one libc call in the mod.
        Some(pages * 4096)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn resident_bytes() -> Option<u64> {
        None
    }
}
