use std::fs::File;
use std::io::Write;
use std::path::Path;
use futures_util::StreamExt;
use reqwest::Client;
use crate::NetError;

/// Progress callback payload for chunked downloads.
#[derive(Debug, Clone, Copy)]
pub struct DownloadChunkProgress {
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
}

/// Chunked HTTP download manager powered by reqwest.
pub struct DownloadManager {
    client: Client,
}

impl DownloadManager {
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .build()
                .unwrap_or_default(),
        }
    }

    /// Download a remote file chunk by chunk to a local path, notifying progress callback.
    pub async fn download_file<F>(
        &self,
        url: &str,
        destination: &Path,
        mut on_progress: F,
    ) -> Result<u64, NetError>
    where
        F: FnMut(DownloadChunkProgress),
    {
        let response = self.client.get(url)
            .send()
            .await
            .map_err(|e| NetError::Download(format!("Download request failed: {e}")))?;

        if !response.status().is_success() {
            return Err(NetError::Download(format!("HTTP error status: {}", response.status())));
        }

        let total_bytes = response.content_length();
        let mut stream = response.bytes_stream();

        let mut file = File::create(destination)
            .map_err(|e| NetError::Download(format!("Failed to create download file: {e}")))?;

        let mut received: u64 = 0;
        while let Some(chunk) = stream.next().await {
            let data = chunk.map_err(|e| NetError::Download(format!("Network chunk error: {e}")))?;
            file.write_all(&data)
                .map_err(|e| NetError::Download(format!("File write error: {e}")))?;
            received += data.len() as u64;

            on_progress(DownloadChunkProgress {
                received_bytes: received,
                total_bytes,
            });
        }

        file.flush()
            .map_err(|e| NetError::Download(format!("Failed to flush download file: {e}")))?;

        Ok(received)
    }
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_download_manager_init() {
        let mgr = DownloadManager::new();
        assert!(mgr.client.get("https://example.com").build().is_ok());
    }
}
