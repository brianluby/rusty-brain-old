# Data Model: Memory Commit Optimization

**Branch**: `013-memory-commit-optimization` | **Date**: 2026-03-18

## Entities

### ObservationBuffer (NEW)

**Location**: `crates/core/src/mind/buffer.rs`
**Visibility**: `pub(crate)` — internal to the core crate

| Field | Type | Description |
|-------|------|-------------|
| `count` | `usize` | Number of observations buffered since last flush |
| `byte_size` | `usize` | Approximate total byte size of buffered observation content |

**Constants**:
- `MAX_BUFFER_COUNT: usize = 500` — auto-flush threshold by count
- `MAX_BUFFER_BYTES: usize = 10 * 1024 * 1024` — auto-flush threshold by size (10MB)

**Methods**:
- `new() -> Self` — initializes with count=0, byte_size=0
- `push(size: usize)` — increments count by 1, adds size to byte_size
- `should_flush() -> bool` — returns true if count >= MAX_BUFFER_COUNT or byte_size >= MAX_BUFFER_BYTES
- `is_empty() -> bool` — returns true if count == 0
- `len() -> usize` — returns count
- `clear()` — resets count and byte_size to 0

**Lifecycle**:
- Created when `Mind` is constructed (empty state)
- `push()` called after each successful `backend.put()` in `remember()`
- `clear()` called after each successful `backend.commit()` in `flush()`
- Destroyed when `Mind` is dropped

**State transitions**:
```
Empty --[push()]--> Buffering
Buffering --[push(), below threshold]--> Buffering
Buffering --[should_flush() == true]--> triggers flush() --> Empty
Buffering --[flush() called]--> Empty
Empty --[flush() called]--> Empty (no-op)
```

### Mind (MODIFIED)

**Location**: `crates/core/src/mind/mod.rs`

**New field**:
| Field | Type | Description |
|-------|------|-------------|
| `buffer` | `ObservationBuffer` | Tracks pending observations for deferred commit |

**Modified methods**:
- `remember()` — calls `put()` without `commit()`, tracks in buffer, auto-flush check
- `save_session_summary()` — calls `put()` + `commit()` directly (bypasses buffer)

**New methods**:
- `flush()` — commits all buffered observations in a single `commit()`, acquires file lock

### Allowed Tool Set (NEW constant)

**Location**: `crates/hooks/src/tool_filter.rs`

| Constant | Type | Value |
|----------|------|-------|
| `ALLOWED_TOOLS` | `&[&str]` | `["Edit", "Write", "NotebookEdit", "Bash"]` |

**Function**:
- `is_tool_allowed(tool_name: &str) -> bool` — exact string comparison against `ALLOWED_TOOLS`

## Relationships

```
Mind 1--1 ObservationBuffer (composition, owned field)
Mind 1--1 MemvidBackend (existing, unchanged)
Mind 1--1 DedupCache (existing, via hooks, unchanged)
PostToolUseHook --> ToolFilter --> Mind::remember()
StopHook --> Mind::flush() --> Mind::save_session_summary()
```

## Validation Rules

- `ObservationBuffer.push()`: no validation needed (size is informational)
- `ObservationBuffer.should_flush()`: threshold comparison only
- `Mind::remember()`: existing validation (read-only check, dedup) unchanged
- `Mind::flush()`: must check `is_empty()` before acquiring lock
- `is_tool_allowed()`: exact match, case-sensitive (tool names from Claude Code are stable)

## Unchanged Entities

The following entities are NOT modified by this feature:
- `Observation` / `ObservationType` — observation data structure unchanged
- `MemvidBackend` trait — `put()` / `commit()` contract unchanged
- `DedupCache` — dedup behavior unchanged, checks happen before `remember()`
- `MindConfig` — no new configuration fields
- `.mv2` file format — no wire format changes
