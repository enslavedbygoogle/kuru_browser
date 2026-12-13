//! crates/kuru-sandbox/src/shared_framebuffer.rs
//! Race-free double-buffered Win32 shared memory surface with SeqLock validation.

use std::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, DUPLICATE_SAME_ACCESS, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE};

/// 64-byte aligned shared header. `seqlock` is odd during publish flip and even when stable.
#[repr(C, align(64))]
pub struct SharedSurfaceHeader {
    pub width: AtomicU32,
    pub height: AtomicU32,
    pub front_index: AtomicU32,
    pub seqlock: AtomicU64,
}

const HEADER_BYTES: usize = 64;

pub struct SharedFramebufferProducer {
    section_handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    frame_bytes: usize,
}

unsafe impl Send for SharedFramebufferProducer {}

impl SharedFramebufferProducer {
    pub fn create(width: u32, height: u32) -> Result<Self, &'static str> {
        let frame_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or("Framebuffer dimensions overflow")?;
        let total_bytes = HEADER_BYTES
            .checked_add(frame_bytes * 2)
            .ok_or("Total shared surface size overflow")?;

        let high = ((total_bytes as u64) >> 32) as u32;
        let low = (total_bytes as u64 & 0xFFFF_FFFF) as u32;

        unsafe {
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                high,
                low,
                std::ptr::null(),
            );
            if handle.is_null() {
                return Err("CreateFileMappingW failed");
            }

            let view = MapViewOfFile(handle, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, total_bytes);
            if view.Value.is_null() {
                CloseHandle(handle);
                return Err("MapViewOfFile (producer) failed");
            }

            let header = &*(view.Value as *const SharedSurfaceHeader);
            header.width.store(width, Ordering::Relaxed);
            header.height.store(height, Ordering::Relaxed);
            header.front_index.store(0, Ordering::Relaxed);
            header.seqlock.store(0, Ordering::Release);

            Ok(Self {
                section_handle: handle,
                view,
                frame_bytes,
            })
        }
    }

    pub fn publish_frame(&mut self, rgba: &[u8]) -> Result<u64, &'static str> {
        if rgba.len() != self.frame_bytes {
            return Err("Frame byte length mismatch");
        }
        unsafe {
            let header = &*(self.view.Value as *const SharedSurfaceHeader);
            let back_idx = 1 - (header.front_index.load(Ordering::Acquire) & 1);
            let dst_offset = HEADER_BYTES + (back_idx as usize) * self.frame_bytes;
            let dst = (self.view.Value as *mut u8).add(dst_offset);

            // Write pixel payload into inactive back buffer first.
            std::ptr::copy_nonoverlapping(rgba.as_ptr(), dst, self.frame_bytes);

            // SeqLock begin (odd), flip front index, SeqLock commit (even).
            let odd = header.seqlock.fetch_add(1, Ordering::AcqRel) + 1;
            debug_assert!(odd % 2 == 1);
            header.front_index.store(back_idx, Ordering::Release);
            let even = header.seqlock.fetch_add(1, Ordering::Release) + 1;
            Ok(even)
        }
    }

    pub fn duplicate_for_pid(&self, target_pid: u32) -> Result<HANDLE, &'static str> {
        unsafe {
            let target_proc = OpenProcess(PROCESS_DUP_HANDLE, 0, target_pid);
            if target_proc.is_null() {
                return Err("OpenProcess(PROCESS_DUP_HANDLE) failed");
            }
            let mut duplicated: HANDLE = std::ptr::null_mut();
            let ok = DuplicateHandle(
                GetCurrentProcess(),
                self.section_handle,
                target_proc,
                &mut duplicated,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            );
            CloseHandle(target_proc);
            if ok == 0 || duplicated.is_null() {
                Err("DuplicateHandle failed")
            } else {
                Ok(duplicated)
            }
        }
    }
}

impl Drop for SharedFramebufferProducer {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.section_handle);
        }
    }
}

pub struct SharedFramebufferConsumer {
    local_handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    frame_bytes: usize,
}

unsafe impl Send for SharedFramebufferConsumer {}

impl SharedFramebufferConsumer {
    /// Attaches a read-only consumer view to an existing shared section `HANDLE`.
    ///
    /// # Safety
    /// `handle` must be a valid Windows file-mapping `HANDLE` sized for `width x height` double-buffered RGBA frames.
    pub unsafe fn attach(handle: HANDLE, width: u32, height: u32) -> Result<Self, &'static str> {
        let frame_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or("Consumer dimensions overflow")?;
        let total_bytes = HEADER_BYTES + frame_bytes * 2;
        unsafe {
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, total_bytes);
            if view.Value.is_null() {
                CloseHandle(handle);
                return Err("MapViewOfFile (consumer) failed");
            }
            Ok(Self {
                local_handle: handle,
                view,
                frame_bytes,
            })
        }
    }

    /// Copies the front buffer into `dst` only if a consistent, newer frame is ready.
    /// Uses SeqLock double-check so a concurrent producer flip never causes torn reads.
    pub fn copy_front_if_newer(&self, last_seq: u64, dst: &mut [u8]) -> Option<u64> {
        if dst.len() != self.frame_bytes {
            return None;
        }
        unsafe {
            let header = &*(self.view.Value as *const SharedSurfaceHeader);
            for _ in 0..3 {
                let seq_before = header.seqlock.load(Ordering::Acquire);
                if seq_before % 2 == 1 || seq_before <= last_seq {
                    return None;
                }
                let front_idx = header.front_index.load(Ordering::Acquire) & 1;
                let src_offset = HEADER_BYTES + (front_idx as usize) * self.frame_bytes;
                let src = (self.view.Value as *const u8).add(src_offset);
                std::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), self.frame_bytes);

                fence(Ordering::Acquire);
                let seq_after = header.seqlock.load(Ordering::Acquire);
                if seq_before == seq_after {
                    return Some(seq_after);
                }
            }
            None
        }
    }
}

impl Drop for SharedFramebufferConsumer {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.local_handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shared_framebuffer_roundtrip() {
        let mut producer = SharedFramebufferProducer::create(100, 100).expect("create producer failed");
        let consumer = unsafe { SharedFramebufferConsumer::attach(producer.section_handle, 100, 100) }.expect("attach consumer failed");

        let frame1 = vec![0xAA; 100 * 100 * 4];
        let seq1 = producer.publish_frame(&frame1).expect("publish failed");

        let mut read_buf = vec![0u8; 100 * 100 * 4];
        let res = consumer.copy_front_if_newer(0, &mut read_buf);
        assert_eq!(res, Some(seq1));
        assert_eq!(read_buf[0], 0xAA);
        assert_eq!(read_buf[999], 0xAA);

        // Asking for newer frame when none published returns None
        assert_eq!(consumer.copy_front_if_newer(seq1, &mut read_buf), None);
    }
}
