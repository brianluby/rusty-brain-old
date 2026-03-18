//! Write API: remember, flush, `save_session_summary`.

use std::sync::MutexGuard;

use chrono::Utc;

use types::{ObservationMetadata, ObservationType, RustyBrainError, SessionSummary, error_codes};

use super::Mind;
use super::buffer::ObservationBuffer;

impl Mind {
    /// Lock the observation buffer, returning a storage error on poison.
    fn lock_buffer(&self) -> Result<MutexGuard<'_, ObservationBuffer>, RustyBrainError> {
        self.buffer.lock().map_err(|_| RustyBrainError::Storage {
            code: error_codes::E_STORAGE_BACKEND,
            message: "buffer mutex poisoned".to_string(),
            source: None,
        })
    }

    /// Invalidate the cached stats so the next `stats()` call recomputes.
    fn invalidate_stats_cache(&self) {
        match self.cached_stats.lock() {
            Ok(mut cache) => *cache = None,
            Err(_) => {
                tracing::warn!("cached_stats mutex poisoned; stats may be stale");
            }
        }
    }

    /// Buffer an observation in memory without committing to disk.
    ///
    /// Calls `backend.put()` to store the frame in the backend's WAL,
    /// then tracks the observation in the internal buffer. Does NOT call
    /// `backend.commit()` — use [`Mind::flush`] to commit.
    ///
    /// Triggers an automatic flush if the buffer reaches the threshold
    /// (500 observations or 10 MB). Auto-flush failure is logged as a
    /// warning but does not cause `remember()` to fail, since the
    /// observation was already written to the WAL by `put()`.
    ///
    /// # Errors
    ///
    /// Returns `RustyBrainError::InvalidInput` if `summary` or `tool_name` is
    /// empty or whitespace-only. Returns `RustyBrainError::Storage` if the
    /// backend `put()` fails.
    #[tracing::instrument(skip(self, content, metadata), fields(obs_type = %obs_type, tool = tool_name))]
    pub fn remember(
        &self,
        obs_type: ObservationType,
        tool_name: &str,
        summary: &str,
        content: Option<&str>,
        metadata: Option<&ObservationMetadata>,
    ) -> Result<String, RustyBrainError> {
        self.require_writable()?;

        // Validate inputs.
        if summary.trim().is_empty() {
            return Err(RustyBrainError::InvalidInput {
                code: error_codes::E_INPUT_EMPTY_FIELD,
                message: "summary must not be empty".to_string(),
            });
        }
        if tool_name.trim().is_empty() {
            return Err(RustyBrainError::InvalidInput {
                code: error_codes::E_INPUT_EMPTY_FIELD,
                message: "tool_name must not be empty".to_string(),
            });
        }

        let id = ulid::Ulid::new().to_string().to_lowercase();
        let timestamp = Utc::now();

        // Build the text payload: summary + optional content.
        let payload = match content {
            Some(c) => format!("{summary}\n\n{c}"),
            None => summary.to_string(),
        };

        let payload_size = payload.len();

        // Labels: observation type.
        let labels = vec![obs_type.to_string()];

        // Tags: tool_name + session_id.
        let tags = vec![tool_name.to_string(), self.session_id.clone()];

        // Metadata: full observation JSON for round-trip fidelity.
        let meta_json = serde_json::json!({
            "id": id,
            "obs_type": obs_type.to_string(),
            "tool_name": tool_name,
            "summary": summary,
            "content": content,
            "timestamp": timestamp.to_rfc3339(),
            "session_id": &self.session_id,
            "metadata": metadata,
        });

        // put() writes to the backend's WAL on disk.
        self.backend
            .put(payload.as_bytes(), &labels, &tags, &meta_json)?;

        // Track in buffer and check threshold in a single lock acquisition.
        // Buffer-mutex is dropped before any potential flush() call below.
        // flush() acquires file-lock then buffer-mutex — no ABBA risk
        // because we release buffer-mutex here first.
        let should_flush = {
            let mut buf = self.lock_buffer()?;
            buf.push(payload_size);
            buf.should_flush()
        };

        self.invalidate_stats_cache();

        tracing::debug!(id = %id, "observation buffered");

        // Auto-flush: log failure as warning rather than propagating, since
        // the observation was already written to the WAL by put() above.
        if should_flush {
            tracing::trace!("auto-flush triggered");
            if let Err(e) = self.flush() {
                tracing::warn!(error = %e, "auto-flush failed; observations remain buffered for next flush");
            }
        }

        Ok(id)
    }

    /// Commit all buffered observations to disk in a single `commit()` call.
    ///
    /// No-op if the buffer is empty. Acquires the cross-process file lock
    /// before committing. The buffer is cleared only after a successful commit;
    /// if `commit()` fails, the buffer is preserved so the caller can retry.
    ///
    /// # Errors
    ///
    /// Returns `RustyBrainError::LockTimeout` if the file lock cannot be
    /// acquired. Returns `RustyBrainError::Storage` if `commit()` fails
    /// or the buffer mutex is poisoned.
    pub fn flush(&self) -> Result<(), RustyBrainError> {
        // Lock ordering: file-lock (via with_lock) → buffer-mutex.
        self.with_lock(|mind| {
            let buf = mind.lock_buffer()?;
            if buf.is_empty() {
                return Ok(());
            }
            drop(buf);

            mind.backend.commit()?;

            // Re-acquire to get accurate count and clear. Safe: if another
            // thread pushed between drop(buf) and here, those observations
            // were included in the commit (they called put() before our
            // commit()).
            let mut buf = mind.lock_buffer()?;
            let count = buf.len();
            let bytes = buf.byte_size();
            buf.clear();

            tracing::trace!(count, bytes, "flush committed");
            mind.invalidate_stats_cache();

            Ok(())
        })
    }

    /// Store a session summary and commit immediately.
    ///
    /// This method calls `put()` + `commit()` directly, bypassing the buffer.
    /// Intended to be called AFTER [`Mind::flush`] in the stop hook.
    ///
    /// # Errors
    ///
    /// Returns `RustyBrainError::InvalidInput` if `summary` is empty.
    /// Returns `RustyBrainError::Storage` if the backend write fails.
    #[tracing::instrument(skip(self, decisions, modified_files))]
    pub fn save_session_summary(
        &self,
        decisions: Vec<String>,
        modified_files: Vec<String>,
        summary: &str,
    ) -> Result<String, RustyBrainError> {
        self.require_writable()?;
        let now = Utc::now();

        let session_summary = SessionSummary::new(
            self.session_id.clone(),
            now,
            now,
            0,
            decisions,
            modified_files,
            summary.to_string(),
        )?;

        let content_json =
            serde_json::to_string(&session_summary).map_err(|e| RustyBrainError::Storage {
                code: error_codes::E_STORAGE_BACKEND,
                message: "failed to serialize session summary".to_string(),
                source: Some(types::StorageSource(e.to_string())),
            })?;

        let store_summary = format!("session_summary: {summary}");
        let payload = format!("{store_summary}\n\n{content_json}");
        let labels = vec![ObservationType::Decision.to_string()];
        let tags = vec!["session_summary".to_string(), self.session_id.clone()];
        let id = ulid::Ulid::new().to_string().to_lowercase();

        let meta_json = serde_json::json!({
            "id": id,
            "obs_type": ObservationType::Decision.to_string(),
            "tool_name": "session_summary",
            "summary": store_summary,
            "content": content_json,
            "timestamp": now.to_rfc3339(),
            "session_id": &self.session_id,
            "metadata": null,
        });

        // put() + commit() directly — bypasses the buffer.
        self.with_lock(|mind| {
            mind.backend
                .put(payload.as_bytes(), &labels, &tags, &meta_json)?;
            mind.backend.commit()?;
            Ok(())
        })?;

        self.invalidate_stats_cache();

        tracing::debug!(id = %id, "session summary stored");

        Ok(id)
    }
}
