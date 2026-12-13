//! crates/kuru-app/src/memory_pressure.rs
//! Debounced Windows low-memory pressure listener with graceful shutdown.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Memory::{
    CreateMemoryResourceNotification, LowMemoryResourceNotification,
};
use windows_sys::Win32::System::Threading::WaitForSingleObject;

pub struct MemoryPressureDaemon {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MemoryPressureDaemon {
    pub fn start<F>(cooldown: Duration, on_low_memory: F) -> Result<Self, &'static str>
    where
        F: Fn() + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        let handle = std::thread::Builder::new()
            .name("kuru-memory-pressure".into())
            .spawn(move || unsafe {
                let notify = CreateMemoryResourceNotification(LowMemoryResourceNotification);
                if notify.is_null() {
                    return;
                }

                let mut last_purge: Option<Instant> = None;

                while !stop_flag.load(Ordering::Relaxed) {
                    let wait = WaitForSingleObject(notify, 1000);
                    if wait == WAIT_OBJECT_0 {
                        let ready = last_purge.map_or(true, |prev| prev.elapsed() >= cooldown);
                        if ready {
                            on_low_memory();
                            last_purge = Some(Instant::now());
                        } else {
                            // Level-triggered guard: avoid 100% CPU spin while RAM remains low.
                            std::thread::sleep(Duration::from_secs(2));
                        }
                    }
                }

                CloseHandle(notify);
            })
            .map_err(|_| "Failed to spawn memory pressure thread")?;

        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for MemoryPressureDaemon {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
