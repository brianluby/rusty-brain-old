# 013-ar-memory-commit-optimization

> **Document Type:** Architecture Review
> **Audience:** LLM agents, human reviewers
> **Status:** Proposed
> **Last Updated:** 2026-03-18 <!-- @auto -->
> **Owner:** bluby <!-- @human-required -->
> **Deciders:** bluby <!-- @human-required -->

---

## Review Tier Legend

| Marker | Tier | Speckit Behavior |
|--------|------|------------------|
| 🔴 `@human-required` | Human Generated | Prompt human to author; blocks until complete |
| 🟡 `@human-review` | LLM + Human Review | LLM drafts → prompt human to confirm/edit; blocks until confirmed |
| 🟢 `@llm-autonomous` | LLM Autonomous | LLM completes; no prompt; logged for audit |
| ⚪ `@auto` | Auto-generated | System fills (timestamps, links); no prompt |

---

## Document Completion Order

> ⚠️ **For LLM Agents:** Complete sections in this order. Do not fill downstream sections until upstream human-required inputs exist.

1. **Summary (Decision)** → requires human input first
2. **Context (Problem Space)** → requires human input
3. **Decision Drivers** → requires human input (prioritized)
4. **Driving Requirements** → extract from PRD, human confirms
5. **Options Considered** → LLM drafts after drivers exist, human reviews
6. **Decision (Selected + Rationale)** → requires human decision
7. **Implementation Guardrails** → LLM drafts, human reviews
8. **Everything else** → can proceed after decision is made

---

## Linkage ⚪ `@auto`

| Document | ID | Relationship |
|----------|-----|--------------|
| Parent PRD | 013-prd-memory-commit-optimization.md | Requirements this architecture satisfies |
| Feature Spec | spec.md | Source specification with clarifications |
| Security Review | 013-sec-memory-commit-optimization.md | Security implications (pending) |
| Supersedes | — | N/A |
| Superseded By | — | N/A |

---

## Summary

### Decision 🔴 `@human-required`
> Add an in-memory observation buffer to `Mind` with threshold-based auto-flush, and a hardcoded tool allowlist gate in the hooks crate.

### TL;DR for Agents 🟡 `@human-review`
> Buffer observations via `put()` without `commit()` in a `Vec` inside `Mind`. A new `flush()` method commits all buffered observations in one `commit()` call. Auto-flush triggers at 500 observations or 10MB. The hooks crate gates observation storage through a hardcoded `ALLOWED_TOOLS` constant — tools not in the set are silently skipped. Do NOT add disk-based buffering, configurable tool sets, or crash recovery.

---

## Context

### Problem Space 🔴 `@human-required`

The PRD identifies a 140x file size inflation caused by per-observation `commit()` overhead in memvid-core (~280KB per commit regardless of content size). The architectural challenge is: how do we batch multiple `put()` calls before a single `commit()` while preserving data integrity, concurrency safety, and the existing hook-driven lifecycle?

The secondary challenge is filtering low-value observations at the hook layer before they reach the Mind API, reducing both storage and search noise.

### Decision Scope 🟡 `@human-review`

**This AR decides:**
- How buffering is implemented inside `Mind` (data structure, lifecycle, threshold logic)
- Where the tool allowlist gate lives and how it integrates with hook dispatch
- How `flush()` interacts with the existing cross-process file lock
- How the stop hook orchestrates flush and session summary

**This AR does NOT decide:**
- Configurable tool filtering (explicitly deferred per PRD W-1)
- Crash recovery for uncommitted observations (explicitly deferred per PRD W-3)
- Observation content compression (explicitly deferred per PRD W-2)
- Changes to the memvid-core `put()`/`commit()` contract

### Current State 🟢 `@llm-autonomous`

The current architecture has `Mind::remember()` calling `put()` + `commit()` on the `MemvidBackend` trait within a single `with_lock()` scope. Every hook invocation (post-tool-use, stop) acquires the file lock, stores one or more observations with individual commits, then releases.

```mermaid
graph TD
    subgraph "Current State"
        PTU[Post-Tool-Use Hook] -->|"each tool use"| DD[Dedup Check]
        DD -->|unique| RM["Mind::remember()"]
        RM --> PUT["backend.put()"]
        PUT --> CMT["backend.commit()"]
        CMT -->|"~280KB overhead"| MV2[".mv2 File"]

        STOP[Stop Hook] -->|"each modified file"| RM2["Mind::remember()"]
        RM2 --> PUT2["backend.put()"]
        PUT2 --> CMT2["backend.commit()"]
        CMT2 -->|"~280KB overhead"| MV2
        STOP -->|"then"| SS["save_session_summary()"]
        SS --> RM3["Mind::remember()"]
        RM3 --> PUT3["backend.put()"]
        PUT3 --> CMT3["backend.commit()"]
        CMT3 -->|"~280KB overhead"| MV2
    end
```

**Key files:**
- `crates/core/src/mind/write.rs:25-100` — `remember()` does `put()` then `commit()` per call
- `crates/core/src/mind/locking.rs:115-148` — `with_lock()` provides cross-process file lock
- `crates/core/src/backend.rs:57-90` — `MemvidBackend` trait with separate `put()` and `commit()`
- `crates/hooks/src/post_tool_use.rs:22-84` — stores every tool use as an observation
- `crates/hooks/src/stop.rs:19-68` — stores modified files + session summary, all with individual commits

### Driving Requirements 🟡 `@human-review`

| PRD Req ID | Requirement Summary | Architectural Implication |
|------------|---------------------|---------------------------|
| M-1 | `remember()` buffers without `commit()` | Mind needs an internal buffer; `remember()` contract changes from put+commit to put+buffer |
| M-2 | `flush()` commits all buffered in single `commit()` | New public method on Mind; must iterate buffered observations |
| M-3 | `flush()` no-op when empty | Buffer must track count/emptiness |
| M-4 | Stop hook calls `flush()` before session summary | Hook orchestration order matters: flush → summary → commit summary |
| M-5, M-6, M-7 | Tool allowlist filtering | Gate needed in hooks crate before `remember()` is called |
| M-8 | Session summary always committed immediately | `save_session_summary()` must call `commit()` directly (not buffer) since it runs after flush |
| M-9 | `flush()` acquires file lock | Lock acquisition moves from `remember()` to `flush()` |
| M-10 | Existing `.mv2` files readable | No wire format changes; only call pattern changes |
| M-11 | Dedup unchanged, before buffering | Dedup check stays in hooks crate, before `remember()` |
| S-1 | Auto-flush at 500 obs / 10MB | Buffer needs size tracking; threshold check in `remember()` |

**PRD Constraints inherited:**
- Rust stable, edition 2024, MSRV 1.85.0
- memvid-core pinned at git rev `fbddef4`; no new external dependencies
- `flush()` must complete in <2 seconds for 100 observations (SC-004)
- Cross-process file lock (fs2) during flush

---

## Decision Drivers 🔴 `@human-required`

1. **File size reduction:** Batching commits must produce file sizes proportional to content, not commit count *(traces to PRD M-1, M-2, SC-001)*
2. **Simplicity:** Minimal changes to existing architecture; no new dependencies, no new I/O paths *(project constitution: crate-first, minimal complexity)*
3. **Correctness:** Existing `.mv2` files remain readable; dedup and locking semantics preserved *(traces to PRD M-10, M-11, M-9)*
4. **Bounded memory:** Buffer must not grow unbounded in long sessions *(traces to PRD S-1)*
5. **Search quality:** Discovery observations must be filtered before storage *(traces to PRD M-5, M-6, M-7)*

---

## Options Considered 🟡 `@human-review`

### Option 0: Status Quo / Do Nothing

**Description:** Keep the current `put()` + `commit()` per observation. No buffering, no filtering.

| Driver | Rating | Notes |
|--------|--------|-------|
| File size reduction | ❌ Poor | 280KB overhead per observation persists; 50-obs session → ~14MB |
| Simplicity | ✅ Good | No changes needed |
| Correctness | ✅ Good | Current behavior is correct, just wasteful |
| Bounded memory | ✅ Good | No buffer to bound |
| Search quality | ❌ Poor | All tools stored; 52% discovery noise |

**Why not viable:** The 140x size inflation makes the memory system impractical for active projects. Search quality degradation renders recall useless. Both problems will worsen as projects grow.

---

### Option 1: In-Memory Vec Buffer with Threshold Auto-Flush

**Description:** Add a `Vec<BufferedObservation>` field to `Mind`. `remember()` calls `put()` but not `commit()`, appending metadata to the buffer. `flush()` calls `commit()` once and clears the buffer. Auto-flush triggers when the buffer reaches 500 observations or 10MB. Tool filtering is a hardcoded `ALLOWED_TOOLS` constant in the hooks crate checked before calling `remember()`.

```mermaid
graph TD
    subgraph "Option 1: In-Memory Buffer"
        PTU[Post-Tool-Use Hook] --> GATE{Tool Allowed?}
        GATE -->|No| SKIP[Skip]
        GATE -->|Yes| DD[Dedup Check]
        DD -->|unique| RM["Mind::remember()"]
        RM --> PUT["backend.put()"]
        PUT --> BUF["Append to Buffer"]
        BUF --> THR{Buffer at Threshold?}
        THR -->|Yes| AF["Auto-flush: commit() + clear"]
        THR -->|No| CONT[Continue]

        STOP[Stop Hook] --> FL["Mind::flush()"]
        FL --> CMT["backend.commit() once"]
        CMT --> MV2[".mv2 File"]
        FL --> SS["save_session_summary()"]
        SS --> PUT2["backend.put()"]
        PUT2 --> CMT2["backend.commit()"]
        CMT2 --> MV2
    end
```

| Driver | Rating | Notes |
|--------|--------|-------|
| File size reduction | ✅ Good | Single commit per session (or per threshold batch); eliminates per-observation overhead |
| Simplicity | ✅ Good | Vec + counter in Mind struct; constant in hooks; no new dependencies |
| Correctness | ✅ Good | `put()`/`commit()` contract unchanged; dedup stays in hooks; locking moves to flush |
| Bounded memory | ✅ Good | 500 obs / 10MB threshold caps memory; auto-flush drains buffer |
| Search quality | ✅ Good | Hardcoded allowlist filters discovery tools before `remember()` |

**Pros:**
- Minimal code changes: buffer field on Mind, threshold check in remember, new flush method
- No new dependencies or I/O paths
- Auto-flush bounds crash-loss window to at most 500 observations
- Tool filtering is a simple constant + contains check

**Cons:**
- Crash before flush loses buffered observations (accepted trade-off per PRD)
- Buffer size tracking is approximate (observation byte size estimated, not exact)

---

### Option 2: Disk-Based Write-Ahead Log (WAL) with Replay

**Description:** Write each observation to a temporary WAL file on disk before `put()`. On `flush()`, replay the WAL into memvid and call `commit()`. On crash recovery, detect orphaned WAL files and replay them on next session start.

```mermaid
graph TD
    subgraph "Option 2: WAL-Based Buffer"
        PTU[Post-Tool-Use Hook] --> GATE{Tool Allowed?}
        GATE -->|No| SKIP[Skip]
        GATE -->|Yes| DD[Dedup Check]
        DD -->|unique| WAL["Write to WAL file"]
        WAL --> CONT[Continue]

        STOP[Stop Hook] --> REPLAY["Replay WAL → put() each"]
        REPLAY --> CMT["backend.commit() once"]
        CMT --> MV2[".mv2 File"]
        REPLAY --> CLEAN["Delete WAL file"]
        CLEAN --> SS["save_session_summary()"]

        CRASH[Next Session Start] --> DETECT["Detect orphaned WAL"]
        DETECT --> REPLAY2["Replay + commit"]
    end
```

| Driver | Rating | Notes |
|--------|--------|-------|
| File size reduction | ✅ Good | Same batching benefit as Option 1 |
| Simplicity | ❌ Poor | New I/O path (WAL), serialization format, crash detection, replay logic |
| Correctness | ⚠️ Medium | WAL replay adds edge cases: partial writes, corrupt WAL, concurrent recovery |
| Bounded memory | ✅ Good | Observations on disk, not in memory |
| Search quality | ✅ Good | Same filtering mechanism |

**Pros:**
- Crash recovery: no observation loss on unexpected termination
- Lower memory footprint (observations on disk)

**Cons:**
- Significant complexity: WAL format, serialization, crash detection, replay, cleanup
- New I/O path with its own failure modes (disk full, permissions, partial writes)
- Double I/O: write to WAL, then replay into memvid
- Marginal benefit: auto-flush threshold already limits crash loss to ≤500 observations
- Contradicts project principle of minimal complexity

---

## Decision

### Selected Option 🔴 `@human-required`
> **Option 1: In-Memory Vec Buffer with Threshold Auto-Flush**

### Rationale 🔴 `@human-required`

Option 1 delivers the full file size reduction and search quality improvement with minimal architectural changes. The in-memory buffer adds a single Vec field and counter to Mind, a threshold check in `remember()`, and a new `flush()` method. No new dependencies, no new I/O paths, no new serialization formats.

Option 2's crash recovery benefit is marginal given the auto-flush threshold limits max loss to 500 observations, and the PRD explicitly accepts crash loss as a trade-off (PRD R-1, W-3). The WAL's complexity (new I/O path, serialization format, crash detection, replay logic) contradicts the project's minimal-complexity principle and introduces more failure modes than it prevents.

Option 0 is not viable — the 140x size inflation is the core problem this feature exists to solve.

#### Simplest Implementation Comparison 🟡 `@human-review`

| Aspect | Simplest Possible | Selected Option | Justification for Complexity |
|--------|-------------------|-----------------|------------------------------|
| Buffer | None (commit per put) | Vec + size counter | Required to batch commits (M-1, M-2) |
| Threshold | None (flush at session end only) | 500 obs / 10MB auto-flush | Bounds memory in long sessions (S-1) |
| Filtering | None (store all tools) | Hardcoded `ALLOWED_TOOLS` constant | Reduces noise 50%+ (M-5, M-6, M-7) |
| Lock timing | Lock per remember() | Lock per flush() | Reduced lock contention; same correctness (M-9) |

**Complexity justified by:** Each addition directly satisfies a PRD Must Have or Should Have requirement. The simplest possible approach (no buffer, no filter) fails to address the core problems. No aspect of the selected option exceeds what the requirements demand.

### Architecture Diagram 🟡 `@human-review`

```mermaid
graph TD
    subgraph "Hooks Crate"
        PTU[Post-Tool-Use Hook] --> GATE{"is_tool_allowed()"}
        GATE -->|"Not in ALLOWED_TOOLS"| SKIP[Skip — no observation]
        GATE -->|"In ALLOWED_TOOLS"| DD[Dedup Check]
        DD -->|Duplicate| SKIP
        DD -->|Unique| CALL["mind.remember()"]

        STOP[Stop Hook] --> FLUSH["mind.flush()"]
        FLUSH --> SS["mind.save_session_summary()"]
    end

    subgraph "Core Crate — Mind"
        CALL --> PUT["backend.put()"]
        PUT --> APPEND["Append to ObservationBuffer"]
        APPEND --> THR{"buffer.should_flush()"}
        THR -->|"count >= 500 or bytes >= 10MB"| AUTOFL["flush(): lock → commit() → clear"]
        THR -->|Below threshold| DONE[Return Ok]

        FLUSH --> FLIMPL["flush(): lock → commit() → clear"]
        FLIMPL --> MV2[".mv2 File"]
        AUTOFL --> MV2

        SS --> SSPUT["backend.put()"]
        SSPUT --> SSCMT["backend.commit()"]
        SSCMT --> MV2
    end
```

---

## Technical Specification

### Component Overview 🟡 `@human-review`

| Component | Responsibility | Interface | Dependencies |
|-----------|---------------|-----------|--------------|
| ObservationBuffer | Tracks pending observations with count and byte size | `push()`, `clear()`, `should_flush()`, `is_empty()`, `len()` | None (plain Rust struct) |
| Mind (modified) | Buffers observations via `remember()`, commits via `flush()` | `remember()`, `flush()`, `save_session_summary()` | ObservationBuffer, MemvidBackend, fs2 lock |
| ToolFilter | Gates observation storage by tool name | `is_tool_allowed(&str) -> bool` | `ALLOWED_TOOLS` constant |
| Post-Tool-Use Hook (modified) | Checks tool allowlist before calling `remember()` | Hook CLI dispatch | ToolFilter, Mind |
| Stop Hook (modified) | Calls `flush()` before `save_session_summary()` | Hook CLI dispatch | Mind |

### Data Flow 🟢 `@llm-autonomous`

```mermaid
sequenceDiagram
    participant H as Post-Tool-Use Hook
    participant TF as ToolFilter
    participant DC as Dedup Cache
    participant M as Mind
    participant BUF as ObservationBuffer
    participant BE as MemvidBackend
    participant F as .mv2 File

    H->>TF: is_tool_allowed("Read")?
    TF-->>H: false → skip

    H->>TF: is_tool_allowed("Edit")?
    TF-->>H: true
    H->>DC: check duplicate?
    DC-->>H: unique
    H->>M: remember(observation)
    M->>BE: put(payload, labels, tags, metadata)
    BE-->>M: Ok(frame_id)
    M->>BUF: push(frame_id, byte_size)
    BUF-->>M: count=1, below threshold
    M-->>H: Ok

    Note over H,F: ... more tool uses ...

    participant S as Stop Hook
    S->>M: flush()
    M->>M: acquire file lock
    M->>BE: commit()
    BE->>F: write all pending frames
    F-->>BE: Ok
    BE-->>M: Ok
    M->>BUF: clear()
    M->>M: release file lock
    M-->>S: Ok

    S->>M: save_session_summary(summary)
    M->>BE: put(summary_payload)
    M->>BE: commit()
    BE->>F: write summary frame
    M-->>S: Ok
```

### Interface Definitions 🟡 `@human-review`

```rust
// --- Core Crate: crates/core/src/mind/buffer.rs (new file) ---

/// Tracks buffered observations for deferred commit.
/// Does not own observation data — that lives in the backend after put().
pub(crate) struct ObservationBuffer {
    /// Number of observations buffered since last flush.
    count: usize,
    /// Approximate total byte size of buffered observation content.
    byte_size: usize,
}

impl ObservationBuffer {
    pub fn new() -> Self;
    /// Record that an observation of `size` bytes was put to the backend.
    pub fn push(&mut self, size: usize);
    /// Returns true if count >= 500 or byte_size >= 10MB.
    pub fn should_flush(&self) -> bool;
    pub fn is_empty(&self) -> bool;
    pub fn len(&self) -> usize;
    /// Reset count and byte_size to zero.
    pub fn clear(&mut self);
}

// --- Core Crate: Mind modifications ---

pub struct Mind {
    // ... existing fields ...
    buffer: ObservationBuffer,  // NEW
}

impl Mind {
    /// Buffers an observation: calls put() on backend, tracks in buffer.
    /// Does NOT call commit(). Triggers auto-flush if threshold reached.
    pub fn remember(&mut self, ...) -> Result<(), MindError>;

    /// Commits all buffered observations in a single commit().
    /// No-op if buffer is empty. Acquires cross-process file lock.
    pub fn flush(&mut self) -> Result<(), MindError>;

    /// Stores session summary and commits immediately.
    /// Called after flush() in the stop hook.
    pub fn save_session_summary(&mut self, ...) -> Result<(), MindError>;
}

// --- Hooks Crate: crates/hooks/src/tool_filter.rs (new file) ---

/// Tools whose observations are stored in memory.
pub const ALLOWED_TOOLS: &[&str] = &["Edit", "Write", "NotebookEdit", "Bash"];

/// Returns true if the tool name is in the allowed set.
pub fn is_tool_allowed(tool_name: &str) -> bool {
    ALLOWED_TOOLS.contains(&tool_name)
}
```

### Key Algorithms/Patterns 🟡 `@human-review`

**Pattern: Deferred Commit with Threshold Flush**

```
remember(observation):
  1. put(observation) → backend buffers the frame
  2. buffer.push(observation.byte_size)
  3. if buffer.should_flush():
       flush()

flush():
  1. if buffer.is_empty(): return Ok (no-op)
  2. acquire cross-process file lock
  3. backend.commit()       // single commit for all pending puts
  4. buffer.clear()
  5. release file lock

stop_hook():
  1. mind.flush()                    // commit any remaining observations
  2. mind.save_session_summary()     // put + commit the summary directly
```

**Note on locking:** Currently `remember()` acquires the lock per call. With buffering, `remember()` no longer needs the lock (only `put()` is called, which doesn't write to disk). The lock moves to `flush()`, which is the only method that calls `commit()`. This reduces lock contention — the lock is held for one `commit()` per flush instead of one per observation.

---

## Constraints & Boundaries

### Technical Constraints 🟡 `@human-review`

**Inherited from PRD:**
- Rust stable, edition 2024, MSRV 1.85.0
- memvid-core pinned at git rev `fbddef4`; no new external crate dependencies
- `flush()` must complete in <2 seconds for 100 buffered observations (SC-004)
- Cross-process file lock (fs2) must be held during `commit()` (M-9)
- Existing `.mv2` files must remain readable without migration (M-10)
- Buffer capped at 500 observations or 10MB (S-1)

**Added by this Architecture:**
- `ObservationBuffer` is `pub(crate)` — not exposed outside the core crate
- `remember()` no longer acquires the file lock; only `flush()` and `save_session_summary()` do
- `save_session_summary()` calls `commit()` directly (not buffered) since it runs after flush in the stop hook
- `ALLOWED_TOOLS` is a module-level constant, not configurable at runtime

### Architectural Boundaries 🟡 `@human-review`

```mermaid
graph TD
    subgraph "This Architecture Owns"
        BUF[ObservationBuffer]
        MIND_MOD["Mind::remember() / flush()"]
        TF[ToolFilter]
        PTU_MOD[Post-Tool-Use Hook modifications]
        STOP_MOD[Stop Hook modifications]
    end

    subgraph "DO NOT MODIFY"
        BE["MemvidBackend trait"]
        MBE["MemvidCoreBackend impl"]
        DEDUP[Dedup Cache]
        LOCK["File Locking (with_lock)"]
    end

    subgraph "Interfaces With (read-only)"
        MV2[".mv2 File Format"]
        MEMVID["memvid-core"]
    end

    MIND_MOD --> BE
    MIND_MOD --> BUF
    MIND_MOD --> LOCK
    PTU_MOD --> TF
    PTU_MOD --> DEDUP
```

- **Owns:** ObservationBuffer, Mind::remember()/flush() logic, ToolFilter, hook modifications
- **Interfaces With:** MemvidBackend trait (calls `put()`/`commit()`), file locking (`with_lock`)
- **Must Not Touch:** MemvidBackend trait definition, memvid-core backend implementation, dedup cache algorithm, `.mv2` wire format

### Implementation Guardrails 🟡 `@human-review`

> ⚠️ **Critical for LLM Agents:**

- [x] **DO NOT** add disk-based buffering or write-ahead logs *(PRD W-3, decision rationale)*
- [x] **DO NOT** make `ALLOWED_TOOLS` configurable *(PRD W-1, clarification decision)*
- [x] **DO NOT** modify the `MemvidBackend` trait or memvid-core *(constraint: pinned dependency)*
- [x] **DO NOT** change the dedup cache algorithm or timing *(PRD M-11)*
- [x] **DO NOT** log observation content at INFO level or above *(project principle)*
- [x] **DO NOT** acquire the file lock in `remember()` — only in `flush()` and `save_session_summary()` *(architecture decision: reduced contention)*
- [x] **MUST** call `put()` in `remember()` — the backend still receives each observation immediately *(PRD M-1)*
- [x] **MUST** call `commit()` only in `flush()` and `save_session_summary()` *(PRD M-2, M-8)*
- [x] **MUST** check `should_flush()` after every `push()` in `remember()` *(PRD S-1)*
- [x] **MUST** call `flush()` before `save_session_summary()` in the stop hook *(PRD M-4)*
- [x] **MUST** check `is_tool_allowed()` before dedup check in post-tool-use hook *(PRD M-5)*

---

## Consequences 🟡 `@human-review`

### Positive
- File size reduced by ~14x for typical sessions (single commit vs. per-observation commits)
- Search quality improved by filtering ~50% of low-value discovery observations
- Lock contention reduced — one lock acquisition per flush instead of per observation
- No new dependencies; buffer is a plain Rust struct
- Backward compatible — existing `.mv2` files remain readable

### Negative
- Crash before flush loses all buffered observations since last auto-flush (max 500 obs / 10MB)
- Buffer byte size tracking is approximate (based on content length, not serialized frame size)
- Hardcoded tool allowlist requires code change to modify (acceptable per clarification)

### Risks & Mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Crash loses buffered observations | Medium | Medium | Auto-flush at 500/10MB limits max loss; existing file uncorrupted (PRD R-1) |
| `put()` without `commit()` leaves WAL entries uncommitted on crash | Low | Low | memvid-core's `put()` writes to the WAL on disk; `commit()` materializes frames and rebuilds the search index. Uncommitted WAL entries may be recovered on reopen — the file remains uncorrupted either way. |
| Buffer byte size estimate inaccurate | Low | Low | 10MB threshold is conservative; real observations are small text (~1-5KB) |
| Lock semantics change breaks concurrent sessions | Low | High | Lock moves from `remember()` to `flush()` — same mutual exclusion, just less frequent; test with concurrent processes |

---

## Implementation Guidance

### Suggested Implementation Order 🟢 `@llm-autonomous`

1. **ObservationBuffer** (`crates/core/src/mind/buffer.rs`) — new struct with `push()`, `should_flush()`, `is_empty()`, `clear()`. Unit tests for threshold logic.
2. **Mind::remember() modification** (`crates/core/src/mind/write.rs`) — remove `commit()` call, add buffer tracking, add auto-flush check. Unit tests verifying no `commit()` per remember.
3. **Mind::flush()** (`crates/core/src/mind/write.rs`) — new method: check empty → lock → commit → clear. Unit tests for no-op case and normal flush.
4. **Mind::save_session_summary() modification** — ensure it calls `put()` + `commit()` directly (not buffered). Verify it works after a flush.
5. **ToolFilter** (`crates/hooks/src/tool_filter.rs`) — `ALLOWED_TOOLS` constant + `is_tool_allowed()`. Unit tests for each tool name.
6. **Post-Tool-Use Hook modification** (`crates/hooks/src/post_tool_use.rs`) — add `is_tool_allowed()` gate before dedup check. Integration tests with allowed and disallowed tools.
7. **Stop Hook modification** (`crates/hooks/src/stop.rs`) — call `flush()` before `save_session_summary()`. Integration test verifying flush-then-summary ordering.
8. **File size validation test** — end-to-end test storing 50 observations, measuring `.mv2` size delta against SC-001 target (<1MB).

### Testing Strategy 🟢 `@llm-autonomous`

| Layer | Test Type | Coverage Target | Notes |
|-------|-----------|-----------------|-------|
| Unit | ObservationBuffer | 100% | Threshold logic, empty/full states, clear |
| Unit | ToolFilter | 100% | All allowed tools, all excluded tools, unknown tools |
| Unit | Mind::remember() | >90% | Verify no commit, buffer tracking, auto-flush trigger |
| Unit | Mind::flush() | >90% | No-op case, normal flush, lock acquisition |
| Integration | Post-Tool-Use Hook | Key paths | Allowed vs. disallowed tools, dedup interaction |
| Integration | Stop Hook | Key paths | Flush-before-summary ordering, crash simulation |
| E2E | File size | SC-001 target | 50 observations → <1MB file size increase |
| E2E | Flush performance | SC-004 target | 100 observations → flush <2s |

### Reference Implementations 🟡 `@human-review`

- `crates/core/src/mind/write.rs:25-100` — current `remember()` implementation to modify *(internal)*
- `crates/core/src/mind/locking.rs:115-148` — `with_lock()` pattern to reuse in `flush()` *(internal)*
- `crates/hooks/src/post_tool_use.rs:55-78` — current hook dispatch to add gate to *(internal)*
- `crates/hooks/src/stop.rs:46-62` — current stop handler to restructure *(internal)*

### Anti-patterns to Avoid 🟡 `@human-review`

- **Don't:** Buffer the observation data itself in `ObservationBuffer`
  - **Why:** The backend already stores frames after `put()` — duplicating data wastes memory
  - **Instead:** Track only count and byte size in the buffer

- **Don't:** Call `commit()` inside `save_session_summary()`'s `remember()` path
  - **Why:** Would re-introduce per-observation commits for the summary
  - **Instead:** `save_session_summary()` should call `put()` + `commit()` directly, bypassing the buffer

- **Don't:** Check `is_tool_allowed()` inside `Mind::remember()`
  - **Why:** Tool filtering is a hook concern, not a core concern
  - **Instead:** Gate in the hooks crate before calling `remember()`

---

## Compliance & Cross-cutting Concerns

### Security Considerations 🟡 `@human-review`

No new security implications. Full details in Security Review (pending).
- Authentication: N/A — local CLI tool
- Authorization: N/A — local filesystem access
- Data handling: Observation content unchanged; buffer is in-memory only, never written to a separate file

### Observability 🟢 `@llm-autonomous`

- **Logging:** TRACE-level log on flush (observation count, byte size flushed). TRACE-level log when tool is filtered. No observation content in logs at INFO or above.
- **Metrics:** None (local CLI, no metrics endpoint)
- **Tracing:** None (no distributed tracing)

### Error Handling Strategy 🟢 `@llm-autonomous`

```
Error Category → Handling Approach
├── put() fails → Return MindError from remember(), do not push to buffer
├── commit() fails → Return MindError from flush(), do NOT clear buffer (allow retry)
├── Lock acquisition fails → Return MindError from flush() after timeout
├── Tool not in allowed set → Silent skip (not an error), return success from hook
└── Dedup rejection → Silent skip, do not call remember()
```

**Critical:** If `commit()` fails in `flush()`, the buffer must NOT be cleared. This allows the caller to retry the flush or gracefully degrade. The backend's WAL state from prior `put()` calls remains valid for a subsequent `commit()` retry.

---

## Migration Plan

### From Current State to Target State

No migration needed. The change is purely behavioral — the same `put()`/`commit()` calls are made to the same `MemvidBackend` trait, just in a different temporal pattern. Existing `.mv2` files are written by the same `commit()` mechanism and remain fully readable.

### Rollback Plan 🔴 `@human-required`

**Rollback Triggers:**
- Existing tests fail after changes (SC-003)
- File corruption detected in `.mv2` after flush
- flush() consistently exceeds 2-second target (SC-004)

**Rollback Decision Authority:** bluby

**Rollback Time Window:** Any time before merge to main

**Rollback Procedure:**
1. `git checkout main -- crates/core/src/mind/write.rs crates/hooks/src/post_tool_use.rs crates/hooks/src/stop.rs`
2. Remove new files: `buffer.rs`, `tool_filter.rs`
3. Run `cargo test` to confirm revert is clean

---

## Open Questions 🟡 `@human-review`

No open questions — all architectural decisions resolved.

---

## Changelog ⚪ `@auto`

| Version | Date | Author | Changes |
|---------|------|--------|---------|
| 0.1 | 2026-03-18 | Claude | Initial proposal |

---

## Decision Record ⚪ `@auto`

| Date | Event | Details |
|------|-------|---------|
| 2026-03-18 | Proposed | Initial draft: in-memory buffer with threshold auto-flush |

---

## Traceability Matrix 🟢 `@llm-autonomous`

| PRD Req ID | Decision Driver | Option Rating | Component | Notes |
|------------|-----------------|---------------|-----------|-------|
| M-1 | File size reduction | Option 1: ✅ | Mind (remember) | put() without commit(); buffer tracks count |
| M-2 | File size reduction | Option 1: ✅ | Mind (flush) | Single commit() for all buffered observations |
| M-3 | Correctness | Option 1: ✅ | Mind (flush) | Buffer emptiness check → no-op |
| M-4 | Correctness | Option 1: ✅ | Stop Hook | flush() called before save_session_summary() |
| M-5 | Search quality | Option 1: ✅ | ToolFilter, Post-Tool-Use Hook | is_tool_allowed() gate before remember() |
| M-6 | Search quality | Option 1: ✅ | ToolFilter | ALLOWED_TOOLS includes Edit, Write, NotebookEdit, Bash |
| M-7 | Search quality | Option 1: ✅ | ToolFilter | ALLOWED_TOOLS excludes Read, Grep, Glob, WebFetch, WebSearch, NotebookRead |
| M-8 | Correctness | Option 1: ✅ | Mind (save_session_summary) | Direct put() + commit(), not buffered |
| M-9 | Correctness | Option 1: ✅ | Mind (flush) | File lock acquired in flush() before commit() |
| M-10 | Correctness | Option 1: ✅ | — | No wire format changes; same commit() mechanism |
| M-11 | Correctness | Option 1: ✅ | Post-Tool-Use Hook | Dedup check unchanged, before remember() |
| S-1 | Bounded memory | Option 1: ✅ | ObservationBuffer, Mind (remember) | should_flush() at 500 obs / 10MB |

---

## Review Checklist 🟢 `@llm-autonomous`

Before marking as Accepted:
- [x] All PRD Must Have requirements appear in Driving Requirements
- [x] Option 0 (Status Quo) is documented
- [x] Simplest Implementation comparison is completed
- [x] Decision drivers are prioritized and addressed
- [x] At least 2 options were seriously considered (Option 1 and Option 2)
- [x] Constraints distinguish inherited vs. new
- [x] Component names are consistent across all diagrams and tables
- [x] Implementation guardrails reference specific PRD constraints
- [x] Rollback triggers and authority are defined
- [x] Security review is linked (pending)
- [x] No open questions blocking implementation

---

## Human Decisions Required

The following decisions need human input:

- [x] Summary Decision (@human-required) - Select the architectural approach
- [x] Problem Space (@human-required) - Validate the architectural challenge
- [x] Decision Drivers (@human-required) - Confirm priority ordering
- [x] Selected Option (@human-required) - Choose between presented options
- [x] Rationale (@human-required) - Confirm trade-off reasoning
- [x] Rollback Plan (@human-required) - Define rollback triggers and authority
- [ ] All @human-review sections - Review LLM-drafted technical details
