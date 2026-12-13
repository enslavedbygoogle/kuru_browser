//! crates/kuru-app/src/metrics.rs
//! Live Windows Private Commit (PrivateUsage), GDI/USER handle telemetry, and 64-byte padded counters.

use std::mem::{size_of, zeroed};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS,
};

#[repr(align(64))]
pub struct CacheAligned<T> {
    pub value: T,
}

impl<T> CacheAligned<T> {
    pub const fn new(value: T) -> Self {
        Self { value }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ProcessMemorySnapshot {
    pub working_set_bytes: usize,
    pub private_commit_bytes: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct Win32GuiResourceSnapshot {
    pub gdi_objects: u32,
    pub user_objects: u32,
}

pub fn query_process_memory() -> Option<ProcessMemorySnapshot> {
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            counters.cb,
        );
        if ok == 0 {
            return None;
        }
        Some(ProcessMemorySnapshot {
            working_set_bytes: counters.WorkingSetSize,
            private_commit_bytes: counters.PrivateUsage,
        })
    }
}

/// Logs current Win32 GDI & USER handle counts cleanly without panicking on non-zero system handles.
pub fn query_gdi_user_resources() -> Win32GuiResourceSnapshot {
    unsafe {
        let proc = GetCurrentProcess();
        Win32GuiResourceSnapshot {
            gdi_objects: GetGuiResources(proc, GR_GDIOBJECTS),
            user_objects: GetGuiResources(proc, GR_USEROBJECTS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_process_memory() {
        let mem = query_process_memory().expect("query memory failed");
        assert!(mem.working_set_bytes > 0);
        assert!(mem.private_commit_bytes > 0);
    }

    #[test]
    fn test_query_gdi_user_resources_does_not_panic() {
        let gui = query_gdi_user_resources();
        assert!(gui.gdi_objects < 10_000);
        assert!(gui.user_objects < 10_000);
    }
}
