use thiserror::Error;

/// Unified root error enum for Kuru Browser subsystem boundaries.
#[derive(Debug, Error)]
pub enum KuruError {
    #[error("Core error: {0}")]
    Core(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Proxy routing error: {0}")]
    Proxy(String),

    #[error("AdBlock error: {0}")]
    AdBlock(String),

    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Media decoding error: {0}")]
    Media(String),

    #[error("Sandbox security error: {0}")]
    Sandbox(String),

    #[error("Engine lifecycle error: {0}")]
    Engine(String),

    #[error("UI error: {0}")]
    Ui(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type KuruResult<T> = Result<T, KuruError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display() {
        let err = KuruError::Network("DNS resolution timed out".into());
        assert_eq!(err.to_string(), "Network error: DNS resolution timed out");
    }
}
