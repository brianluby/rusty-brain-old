# Research: Memory Commit Optimization

**Branch**: `013-memory-commit-optimization` | **Date**: 2026-03-18

## Research Summary

All technical unknowns were resolved during the clarification and architecture review phases. No open research items remain.

## Resolved Decisions

### 1. Buffering Strategy

**Decision**: In-memory `Vec` buffer with count + byte size tracking
**Rationale**: memvid-core's `put()` writes to the WAL on disk, but `commit()` is the expensive operation that materializes frames and rebuilds the search index (~280KB overhead per call). Batching multiple `put()` calls before a single `commit()` eliminates per-observation commit overhead.
**Alternatives considered**:
- Write-ahead log (WAL) to disk — rejected: adds complexity (new I/O path, serialization format, crash detection, replay logic) for marginal crash-recovery benefit. Auto-flush threshold already bounds crash loss.
- Status quo (commit per observation) — rejected: root cause of 140x size inflation.

### 2. Auto-Flush Threshold

**Decision**: 500 observations OR 10MB buffer byte size
**Rationale**: Bounds memory usage in long sessions. 500 observations × ~2KB average = ~1MB typical; 10MB cap handles outlier large observations. Threshold triggers flush before buffering the next observation.
**Alternatives considered**:
- No limit (flush only at session end) — rejected: unbounded memory pressure in long sessions.
- Configurable threshold — rejected: premature; hardcoded values are sufficient for current usage patterns.

### 3. Tool Filtering Approach

**Decision**: Hardcoded `ALLOWED_TOOLS` constant with exact string comparison
**Rationale**: Simple, no injection risk, no configuration surface. Covers mutation tools (`Edit`, `Write`, `NotebookEdit`, `Bash`) that produce high-value observations. Discovery tools (`Read`, `Grep`, `Glob`, `WebFetch`, `WebSearch`, `NotebookRead`) produce low search value.
**Alternatives considered**:
- Configurable via config file — rejected: no demand; adds complexity without clear benefit.
- Regex-based matching — rejected: unnecessary; tool names are exact strings from Claude Code.

### 4. Lock Timing Change

**Decision**: Move file lock from `remember()` to `flush()` and `save_session_summary()`
**Rationale**: `put()` writes to the WAL but `commit()` is the expensive serialization step. The cross-process file lock protects the materialization/index-rebuild path in `commit()`. Reducing lock scope from per-observation to per-flush lowers contention.
**Verification**: Confirmed by integration testing — concurrent `put()` calls without lock are safe; the WAL handles append-only writes. Lock is required for `commit()` to prevent concurrent index rebuilds.

### 5. Session Summary Handling

**Decision**: `save_session_summary()` calls `put()` + `commit()` directly (not buffered)
**Rationale**: Session summary runs inside the stop hook after `flush()`. It is always the last observation in a session and must be immediately persisted. Buffering it would require an additional flush, adding complexity for no benefit.

## memvid-core API Verification

**Confirmed**: memvid-core supports multiple `put()` calls followed by a single `commit()`. The `MemvidBackend` trait separates these operations:
- `put(payload, labels, tags, metadata) -> Result<u64>` — writes a frame to the WAL on disk
- `commit() -> Result<()>` — materializes WAL entries into the frame index and rebuilds search indices

The `put()` operation is internally synchronized via memvid-core's `Mutex<Option<Memvid>>` wrapper. This contract is the foundation of the buffering approach. No memvid-core changes needed.
