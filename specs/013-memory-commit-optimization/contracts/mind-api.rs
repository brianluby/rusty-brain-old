// Interface Contract: Mind API Changes for 013-memory-commit-optimization
//
// This file documents the contract (signatures + behavioral invariants).
// It is NOT compiled code — it serves as a reference for implementation.

// =============================================================================
// NEW: ObservationBuffer (crates/core/src/mind/buffer.rs)
// =============================================================================

/// Maximum number of observations before auto-flush.
const MAX_BUFFER_COUNT: usize = 500;

/// Maximum byte size of buffered content before auto-flush (10MB).
const MAX_BUFFER_BYTES: usize = 10 * 1024 * 1024;

/// Tracks buffered observations for deferred commit.
/// Does not own observation data — that lives in the backend after put().
pub(crate) struct ObservationBuffer {
    count: usize,
    byte_size: usize,
}

impl ObservationBuffer {
    /// Creates an empty buffer.
    pub fn new() -> Self;

    /// Records that an observation of `size` bytes was put to the backend.
    /// Invariant: count and byte_size increase monotonically until clear().
    pub fn push(&mut self, size: usize);

    /// Returns true if count >= MAX_BUFFER_COUNT or byte_size >= MAX_BUFFER_BYTES.
    pub fn should_flush(&self) -> bool;

    /// Returns true if count == 0.
    pub fn is_empty(&self) -> bool;

    /// Returns the number of buffered observations.
    pub fn len(&self) -> usize;

    /// Resets count and byte_size to zero.
    /// Invariant: after clear(), is_empty() == true && should_flush() == false.
    pub fn clear(&mut self);
}

// =============================================================================
// MODIFIED: Mind (crates/core/src/mind/mod.rs, write.rs)
// =============================================================================

pub struct Mind {
    // ... existing fields unchanged ...
    buffer: ObservationBuffer, // NEW: tracks pending observations
}

impl Mind {
    /// Buffers an observation in memory.
    ///
    /// Contract:
    /// - Calls backend.put() to store the frame in the backend's memory.
    /// - Does NOT call backend.commit().
    /// - Does NOT acquire the file lock.
    /// - Tracks the observation in the buffer (push).
    /// - If buffer.should_flush() after push, calls self.flush().
    /// - Returns MindError if read-only or if put() fails.
    /// - If put() fails, does NOT push to buffer.
    pub fn remember(
        &mut self,
        obs_type: ObservationType,
        tool_name: &str,
        summary: &str,
        content: Option<&str>,
        metadata: Option<&str>,
    ) -> Result<(), MindError>;

    /// Commits all buffered observations to the backend in a single commit().
    ///
    /// Contract:
    /// - No-op (returns Ok) if buffer.is_empty().
    /// - Acquires cross-process file lock before commit().
    /// - Calls backend.commit() exactly once.
    /// - Calls buffer.clear() ONLY after commit() succeeds.
    /// - If commit() fails, buffer is NOT cleared (allows retry).
    /// - Releases file lock after commit (success or failure).
    pub fn flush(&mut self) -> Result<(), MindError>;

    /// Stores a session summary and commits immediately.
    ///
    /// Contract (MODIFIED):
    /// - Calls backend.put() with the summary payload.
    /// - Calls backend.commit() immediately (does NOT buffer).
    /// - Acquires file lock for the commit.
    /// - Intended to be called AFTER flush() in the stop hook.
    pub fn save_session_summary(
        &mut self,
        summary: &str,
    ) -> Result<(), MindError>;
}

// =============================================================================
// NEW: Tool Filter (crates/hooks/src/tool_filter.rs)
// =============================================================================

/// Tools whose observations are stored in memory.
/// Mutation tools only — discovery tools (Read, Grep, etc.) are excluded.
pub const ALLOWED_TOOLS: &[&str] = &["Edit", "Write", "NotebookEdit", "Bash"];

/// Returns true if the tool name is in the allowed set.
///
/// Contract:
/// - Exact string comparison, case-sensitive.
/// - Unknown/new tool names return false.
/// - Empty string returns false.
pub fn is_tool_allowed(tool_name: &str) -> bool;

// =============================================================================
// MODIFIED: Post-Tool-Use Hook (crates/hooks/src/post_tool_use.rs)
// =============================================================================

// Current flow:
//   1. Parse hook input
//   2. Dedup check
//   3. Open mind
//   4. mind.remember()
//
// New flow:
//   1. Parse hook input
//   2. **is_tool_allowed() check** ← NEW (before dedup, before open_mind)
//   3. Dedup check
//   4. Open mind
//   5. mind.remember()

// =============================================================================
// MODIFIED: Stop Hook (crates/hooks/src/stop.rs)
// =============================================================================

// Current flow:
//   1. Detect modified files
//   2. Open mind
//   3. with_lock: remember() each file + save_session_summary()
//
// New flow:
//   1. Detect modified files
//   2. Open mind
//   3. remember() each file (no lock, no commit)
//   4. **mind.flush()** ← NEW (single commit for all files)
//   5. mind.save_session_summary() (put + commit directly)
