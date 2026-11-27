//! Peak resident memory of the current process.

/// Peak resident set size in bytes: `PeakWorkingSetSize` on Windows,
/// `getrusage` `ru_maxrss` on macOS, `None` elsewhere or on failure.
pub fn peak_rss_bytes() -> Option<u64> {
    imp::peak_rss_bytes()
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    pub fn peak_rss_bytes() -> Option<u64> {
        let mut counters =
            PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
        // SAFETY: `counters` is a valid, writable PROCESS_MEMORY_COUNTERS whose
        // `cb` matches its size; the pseudo-handle from GetCurrentProcess needs
        // no closing.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
        (ok != 0).then_some(counters.PeakWorkingSetSize as u64)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    pub fn peak_rss_bytes() -> Option<u64> {
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
        // SAFETY: getrusage writes a full rusage into the provided pointer.
        let rc = unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) };
        if rc != 0 {
            return None;
        }
        // SAFETY: getrusage succeeded, so the struct is initialized.
        let usage = unsafe { usage.assume_init() };
        // On macOS ru_maxrss is in bytes (on Linux it is KiB).
        u64::try_from(usage.ru_maxrss).ok()
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    pub fn peak_rss_bytes() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn peak_rss_is_reported() {
        assert!(peak_rss_bytes().unwrap() > 1_000_000);
    }
}
