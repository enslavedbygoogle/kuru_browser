use std::mem::size_of;
use crate::SandboxError;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject,
    JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

/// RAII wrapper for a Windows Job Object restricting renderer memory and lifecycle.
pub struct SandboxJob {
    handle: HANDLE,
}

impl SandboxJob {
    /// Create and configure a restricted job object.
    pub fn create_restricted(max_memory_bytes: usize, max_processes: u32) -> Result<Self, SandboxError> {
        unsafe {
            let handle = CreateJobObjectW(None, PCWSTR::null())
                .map_err(|e| SandboxError::Win32(format!("CreateJobObject failed: {e}")))?;

            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                | JOB_OBJECT_LIMIT_JOB_MEMORY
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            info.JobMemoryLimit = max_memory_bytes;
            info.BasicLimitInformation.ActiveProcessLimit = max_processes;

            let ok = SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );

            if let Err(e) = ok {
                let _ = CloseHandle(handle);
                return Err(SandboxError::Win32(format!("SetInformationJobObject failed: {e}")));
            }

            Ok(Self { handle })
        }
    }

    /// Assign a child process to this job container.
    pub fn assign_process(&self, process_handle: HANDLE) -> Result<(), SandboxError> {
        unsafe {
            AssignProcessToJobObject(self.handle, process_handle)
                .map_err(|e| SandboxError::Win32(format!("AssignProcessToJobObject failed: {e}")))?;
            Ok(())
        }
    }

    pub fn raw_handle(&self) -> HANDLE {
        self.handle
    }
}

impl Drop for SandboxJob {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_restricted_job() {
        let job = SandboxJob::create_restricted(1024 * 1024 * 512, 4);
        assert!(job.is_ok());
    }
}
