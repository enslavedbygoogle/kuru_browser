//! kuru-sandbox: Windows OS containment subsystem for Kuru Browser.
//!
//! Enforces process isolation via Win32 AppContainer security profiles,
//! restricts hardware and lifecycle limits with Windows Job Objects,
//! and provides secure length-prefixed IPC framing between broker and workers.

pub mod appcontainer;
pub mod job;
pub mod ipc;
pub mod shared_framebuffer;

pub use appcontainer::AppContainerProfile;
pub use job::SandboxJob;
pub use ipc::{decode_frame, encode_frame};
pub use shared_framebuffer::{SharedFramebufferConsumer, SharedFramebufferProducer};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SandboxError {
    #[error("Win32 API error: {0}")]
    Win32(String),

    #[error("AppContainer security error: {0}")]
    AppContainer(String),

    #[error("Job Object containment error: {0}")]
    Job(String),

    #[error("IPC framing error: {0}")]
    Ipc(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sandbox_integration() {
        let frame = encode_frame(1, b"ping").unwrap();
        let (msg_type, payload, _) = decode_frame(&frame).unwrap().unwrap();
        assert_eq!(msg_type, 1);
        assert_eq!(payload, b"ping");
    }
}
