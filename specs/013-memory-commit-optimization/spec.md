# Feature Specification: Memory Commit Optimization

**Feature Branch**: `013-memory-commit-optimization`
**Created**: 2026-03-17
**Status**: Draft
**Input**: User description: "Remove the per-observation commit overhead and reduce low-value observation noise in rusty-brain's memory system."

## Clarifications

### Session 2026-03-17

- Q: Should there be a buffer size limit that triggers an automatic mid-session flush? → A: Yes, auto-flush at a threshold (e.g., 500 observations or 10MB buffer).
- Q: Should users be able to override the allowed tool set? → A: No, hardcoded default only — no user override mechanism.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Deferred Commit for Smaller Memory Files (Priority: P1)

As a developer using rusty-brain with Claude Code, I want observation storage to batch commits at session end so that my memory file stays small and proportional to actual content rather than commit count.

Currently, every tool use triggers `put()` + `commit()` in memvid, resulting in ~280KB overhead per observation. Over 352 observations across 10 sessions in a real project, this produced a 100MB `.mv2` file for content that should occupy ~700KB. By deferring commits to session end, file size should drop by an order of magnitude.

**Why this priority**: This is the root cause of the 100MB file size problem. Without this fix, observation filtering alone cannot prevent memory files from growing out of control in active projects.

**Independent Test**: Can be tested by storing multiple observations and verifying only one commit occurs (at flush time), and that the resulting file size is dramatically smaller than one-commit-per-observation.

**Acceptance Scenarios**:

1. **Given** a new session with 50 tool uses, **When** the session ends normally (stop hook fires), **Then** all observations are persisted in a single commit and the file size increase is proportional to content volume, not commit count.
2. **Given** a session where `remember()` is called 10 times, **When** `flush()` is called once, **Then** all 10 observations are searchable and the backend received exactly one `commit()`.
3. **Given** a session that crashes before the stop hook fires, **When** the next session starts, **Then** uncommitted observations from the crashed session are lost (acceptable trade-off), and the existing file remains uncorrupted.

---

### User Story 2 - Observation Filtering to Improve Search Quality (Priority: P2)

As a developer querying my memory, I want low-value discovery observations (file reads, searches, web fetches) excluded by default so that search results return meaningful context instead of raw tool traces.

Currently, 182 of 352 observations are discovery traces ("Read /path", "Searched for X") that pollute search results. When asking "what were the last sprints?", the system returns grep output instead of meaningful session summaries.

**Why this priority**: Improves search quality and reduces storage volume. Secondary to the commit fix because even filtered observations would still bloat the file without deferred commits.

**Independent Test**: Can be tested by running the post-tool-use hook with various tool names and verifying that only allowed tools produce stored observations.

**Acceptance Scenarios**:

1. **Given** the default configuration, **When** a `Read` tool use fires the post-tool-use hook, **Then** no observation is stored in memory.
2. **Given** the default configuration, **When** an `Edit` tool use fires the post-tool-use hook, **Then** the observation is stored normally.
3. **Given** the default configuration, **When** a `Bash` tool use fires the post-tool-use hook, **Then** the observation is stored normally.
4. **Given** the default configuration, **When** the stop hook fires, **Then** the session summary is always stored regardless of filter settings.

---

### User Story 3 - File Size Guard Removal (Priority: P3)

As a developer with a large memory file, I want no hard-coded file size limit so that my memory system works regardless of how large the file grows.

The 100MB `MAX_FILE_SIZE` constant in `file_guard.rs` has already been removed on main. This story captures the change for spec completeness and traceability.

**Why this priority**: Already implemented. Included here so the full scope of changes is tracked in one place.

**Independent Test**: Can be tested by validating a file larger than 100MB passes file validation without error.

**Acceptance Scenarios**:

1. **Given** a memory file of 150MB, **When** file validation runs, **Then** it succeeds without error.
2. **Given** a memory file of 150MB, **When** read-only validation runs, **Then** it succeeds without error.

---

### Edge Cases

- What happens when a session crashes before `flush()` is called? Observations from that session are lost. The existing `.mv2` file must remain uncorrupted.
- What happens when `flush()` is called with zero pending observations? It succeeds as a no-op without calling `commit()`.
- What happens when `remember()` is called on a read-only Mind? It returns an error before attempting to buffer, same as today.
- What happens when the dedup cache rejects an observation? The observation is not buffered.
- What happens with concurrent sessions writing to the same `.mv2`? The cross-process file lock ensures only one session flushes at a time. Buffered observations from concurrent sessions are serialized at flush time.
- What happens when an unknown/new tool name fires a post-tool-use hook? It is treated as not in the allowed set and skipped by default.
- What happens when the buffer reaches the auto-flush threshold mid-session? `remember()` triggers an automatic `flush()` before buffering the new observation, producing an additional commit. The session-end flush commits any remaining observations.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `Mind::remember()` MUST buffer observations in memory without calling `commit()` on the backend.
- **FR-002**: A new `Mind::flush()` method MUST commit all buffered observations to the backend in a single `commit()` call.
- **FR-003**: `flush()` MUST be a no-op (no `commit()` call) when no observations have been buffered since the last flush.
- **FR-004**: The stop hook MUST call `flush()` to persist all buffered observations before generating the session summary.
- **FR-005**: The post-tool-use hook MUST skip observation storage for tools not in the allowed set.
- **FR-006**: The default allowed tool set MUST include: `Edit`, `Write`, `NotebookEdit`, `Bash`.
- **FR-007**: The default allowed tool set MUST exclude: `Read`, `Grep`, `Glob`, `WebFetch`, `WebSearch`, `NotebookRead`.
- **FR-008**: Session summaries stored via `save_session_summary()` MUST always be persisted (committed immediately since they run inside the stop hook after flush).
- **FR-009**: The `FileTooLarge` size guard MUST be removed from `file_guard.rs` (already done).
- **FR-010**: Existing `.mv2` files MUST remain readable without migration.
- **FR-011**: The dedup cache behavior MUST remain unchanged — dedup checks happen before buffering.
- **FR-012**: `flush()` MUST acquire the cross-process file lock before committing.
- **FR-013**: `Mind::remember()` MUST trigger an automatic `flush()` when the buffer reaches a size threshold (500 observations or 10MB of buffered content), ensuring long sessions do not accumulate unbounded memory pressure.

### Key Entities

- **Observation Buffer**: In-memory collection of pending observations that have been `put()` to the backend but not yet committed. Cleared after a successful flush. Subject to a size threshold (500 observations or 10MB) that triggers automatic mid-session flush to bound memory usage.
- **Allowed Tool Set**: The set of tool names whose observations are eligible for storage. Defined as a constant in the hooks crate. Tools not in this set are silently skipped.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A session with 50 observations produces a file size increase of less than 1MB (vs. ~14MB today with per-observation commits at ~280KB each).
- **SC-002**: The number of stored observations per session decreases by at least 50% with default filtering (based on the real-world ratio of 182 discovery / 352 total).
- **SC-003**: All existing tests continue to pass after the changes.
- **SC-004**: The `flush()` operation completes in under 2 seconds for 100 buffered observations.
