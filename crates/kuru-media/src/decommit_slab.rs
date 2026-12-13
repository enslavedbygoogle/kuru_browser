//! crates/kuru-media/src/decommit_slab.rs
//! Safe, deadlock-free Win32 VirtualAlloc/VirtualFree(MEM_DECOMMIT) buffer for large rasters.

use std::ptr::NonNull;
use windows_sys::Win32::System::Memory::{
    VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE,
    PAGE_READWRITE,
};

const OS_PAGE_SIZE: usize = 4096;

#[inline]
const fn align_up(value: usize, align: usize) -> usize {
    (value + (align - 1)) & !(align - 1)
}

pub struct DecommitBuffer {
    base: NonNull<u8>,
    reserved_bytes: usize,
    committed_bytes: usize,
}

// SAFETY: DecommitBuffer uniquely owns its virtual address range.
unsafe impl Send for DecommitBuffer {}

impl DecommitBuffer {
    /// Reserves virtual address space at 0 bytes Private Commit.
    pub fn reserve(max_bytes: usize) -> Result<Self, &'static str> {
        let reserved_bytes = align_up(max_bytes.max(OS_PAGE_SIZE), OS_PAGE_SIZE);
        let ptr = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                reserved_bytes,
                MEM_RESERVE,
                PAGE_READWRITE,
            )
        };

        let base = NonNull::new(ptr.cast::<u8>())
            .ok_or("VirtualAlloc(MEM_RESERVE) failed")?;

        Ok(Self {
            base,
            reserved_bytes,
            committed_bytes: 0,
        })
    }

    /// Commits only the exact page-aligned bytes needed and returns a mutable slice.
    pub fn commit_mut(&mut self, len: usize) -> Result<&mut [u8], &'static str> {
        if len > self.reserved_bytes {
            return Err("Requested size exceeds reserved virtual range");
        }
        let target_commit = align_up(len, OS_PAGE_SIZE);

        if target_commit > self.committed_bytes {
            let delta = target_commit - self.committed_bytes;
            let commit_start = unsafe { self.base.as_ptr().add(self.committed_bytes) };
            let res = unsafe {
                VirtualAlloc(
                    commit_start.cast(),
                    delta,
                    MEM_COMMIT,
                    PAGE_READWRITE,
                )
            };
            if res.is_null() {
                return Err("VirtualAlloc(MEM_COMMIT) failed");
            }
            self.committed_bytes = target_commit;
        }

        // SAFETY: `len <= target_commit <= self.committed_bytes` and uniquely borrowed.
        Ok(unsafe { std::slice::from_raw_parts_mut(self.base.as_ptr(), len) })
    }

    /// Drops Private Commit back to 0 bytes immediately while preserving virtual reservation.
    pub fn decommit_all(&mut self) {
        if self.committed_bytes > 0 {
            let ok = unsafe {
                VirtualFree(
                    self.base.as_ptr().cast(),
                    self.committed_bytes,
                    MEM_DECOMMIT,
                )
            };
            if ok != 0 {
                self.committed_bytes = 0;
            }
        }
    }

    pub fn committed_bytes(&self) -> usize {
        self.committed_bytes
    }
}

impl Drop for DecommitBuffer {
    fn drop(&mut self) {
        // SAFETY: Releases the full reserved virtual address range cleanly.
        unsafe {
            VirtualFree(self.base.as_ptr().cast(), 0, MEM_RELEASE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decommit_buffer_lifecycle() {
        let mut buf = DecommitBuffer::reserve(1024 * 1024).expect("reserve failed");
        assert_eq!(buf.committed_bytes(), 0);

        let slice = buf.commit_mut(65536).expect("commit failed");
        assert_eq!(slice.len(), 65536);

        slice[0] = 0xAA;
        slice[65535] = 0xBB;
        assert_eq!(slice[0], 0xAA);
        assert_eq!(slice[65535], 0xBB);

        assert_eq!(buf.committed_bytes(), 65536);

        buf.decommit_all();
        assert_eq!(buf.committed_bytes(), 0);
    }
}
