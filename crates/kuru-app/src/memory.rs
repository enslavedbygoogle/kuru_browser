//! crates/kuru-app/src/memory.rs
//! Production memory management with active Windows MEM_DECOMMIT and segment purges.

/// Forces the allocator and OS heaps to purge abandoned segments and invoke
/// VirtualFree(MEM_DECOMMIT) on unused pages across heaps.
/// Called after discarding idle tabs or on OS low-memory pressure signals.
pub fn force_allocator_decommit() {
    // 1. Purge mimalloc segments across thread caches
    unsafe {
        libmimalloc_sys::mi_collect(true);
    }

    // 2. Compact the Windows NT Process Heap
    unsafe {
        use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapCompact};
        let heap = GetProcessHeap();
        if !heap.is_null() {
            HeapCompact(heap, 0);
        }
    }
}

/// Tunes purge delay once at startup before spawning worker threads.
/// 200 ms balances browsing responsiveness with fast Private Commit recovery.
/// `mi_option_purge_delay` is index 15 in the mimalloc options enum.
const MI_OPTION_PURGE_DELAY: libmimalloc_sys::mi_option_t = 15;

pub fn configure_low_commit_allocator() {
    unsafe {
        libmimalloc_sys::mi_option_set(MI_OPTION_PURGE_DELAY, 200);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_allocator_decommit_invocation() {
        configure_low_commit_allocator();
        force_allocator_decommit();
    }
}
