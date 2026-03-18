# 013-prd-memory-commit-optimization

> **Document Type:** Product Requirements Document
> **Audience:** LLM agents, human reviewers
> **Status:** Ready
> **Last Updated:** 2026-03-18 <!-- @auto -->
> **Owner:** bluby <!-- @human-required -->

**Feature Branch**: `013-memory-commit-optimization`
**Created**: 2026-03-18
**Status**: Ready
**Input**: User description: "Remove the per-observation commit overhead and reduce low-value observation noise in rusty-brain's memory system."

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

1. **Context** (Background, Scope) → requires human input first
2. **Problem Statement & User Scenarios** → requires human input
3. **Requirements** (Must/Should/Could/Won't) → requires human input
4. **Technical Constraints** → human review
5. **Diagrams, Data Model, Interface** → LLM can draft after above exist
6. **Acceptance Criteria** → derived from requirements
7. **Everything else** → can proceed

---

## Context

### Background 🔴 `@human-required`

rusty-brain's memory system stores developer observations via memvid-encoded `.mv2` files. The current implementation calls `commit()` after every `put()` operation, producing ~280KB of overhead per observation regardless of content size. In a real-world project with 352 observations across 10 sessions, this produced a 100MB file for content that should occupy ~700KB. Additionally, over half of stored observations are low-value discovery traces (file reads, grep results) that pollute search quality. This feature addresses both the storage bloat and the signal-to-noise problem.

### Scope Boundaries 🟡 `@human-review`

**In Scope:**
- Deferred commit batching in `Mind::remember()` / `Mind::flush()` (core crate)
- Auto-flush threshold to bound in-memory buffer size
- Observation filtering by tool name in the post-tool-use hook (hooks crate)
- Removal of the `FileTooLarge` size guard (already done, captured for traceability)
- Stop hook integration to flush before session summary

**Out of Scope:**
- User-configurable allowed tool set — hardcoded default is sufficient; can be added later if requested
- Migration tooling for existing `.mv2` files — existing files remain readable as-is
- Compression of observation content before storage — orthogonal optimization
- Remote/network-based memory backends — out of scope per project principles
- Changes to the dedup cache algorithm — dedup behavior remains unchanged

### Glossary 🟡 `@human-review`

| Term | Definition |
|------|------------|
| Observation | A unit of memory stored by rusty-brain, typically derived from a tool use event |
| Observation Buffer | In-memory collection of observations that have been `put()` but not yet `commit()`-ted |
| Flush | The act of committing all buffered observations to the memvid backend in a single `commit()` call |
| Auto-flush | Automatic flush triggered when the buffer reaches a size threshold (500 observations or 10MB) |
| Allowed Tool Set | Hardcoded set of tool names whose observations are eligible for storage (`Edit`, `Write`, `NotebookEdit`, `Bash`) |
| Discovery Observation | Low-value observation from read-only tools (`Read`, `Grep`, `Glob`, etc.) that pollutes search results |
| `.mv2` file | Memvid-encoded binary file storing all observations for a project |
| Stop Hook | Claude Code hook that fires at session end, triggering flush and session summary |

### Related Documents ⚪ `@auto`

| Document | Link | Relationship |
|----------|------|--------------|
| Feature Spec | spec.md | Source specification with clarifications |
| Architecture Review | ar.md | Defines technical approach (pending) |
| Security Review | sec.md | Risk assessment (pending) |

---

## Problem Statement 🔴 `@human-required`

rusty-brain's memory system suffers from two compounding problems that render it impractical for active projects:

**Storage bloat from per-observation commits.** Every tool use triggers a `put()` + `commit()` cycle in memvid, each commit adding ~280KB of overhead regardless of content size. A real project with 352 observations across 10 sessions produced a 100MB `.mv2` file for content totaling ~700KB — a 140x size inflation. This makes memory files unwieldy to store, transfer, and back up, and will only worsen as projects grow.

**Search quality degradation from observation noise.** Over half of stored observations (182/352 in the measured project) are low-value discovery traces — raw file reads, grep results, web fetch outputs. These dominate search results, causing queries like "what were the last sprints?" to return grep output instead of meaningful session summaries. The cost of not solving this is a memory system that stores everything but recalls nothing useful.

---

## User Scenarios & Testing 🔴 `@human-required`

### User Story 1 — Deferred Commit for Smaller Memory Files (Priority: P1)

As a developer using rusty-brain with Claude Code, I want observation storage to batch commits at session end so that my memory file stays small and proportional to actual content rather than commit count.

> As a developer, I want observations batched into a single commit per session so that my `.mv2` file grows proportionally to content volume, not commit count.

**Why this priority**: This is the root cause of the 100MB file size problem. Without this fix, observation filtering alone cannot prevent memory files from growing out of control in active projects.

**Independent Test**: Store multiple observations and verify only one `commit()` occurs at flush time. Measure file size increase and confirm it is proportional to content volume.

**Acceptance Scenarios**:
1. **Given** a new session with 50 tool uses, **When** the session ends normally (stop hook fires), **Then** all observations are persisted in a single commit and the file size increase is proportional to content volume, not commit count.
2. **Given** a session where `remember()` is called 10 times, **When** `flush()` is called once, **Then** all 10 observations are searchable and the backend received exactly one `commit()`.
3. **Given** a session that crashes before the stop hook fires, **When** the next session starts, **Then** uncommitted observations from the crashed session are lost (acceptable trade-off), and the existing file remains uncorrupted.
4. **Given** a long session where the buffer reaches 500 observations, **When** `remember()` is called with the 501st observation, **Then** an automatic flush commits the buffered 500 before buffering the new one.

---

### User Story 2 — Observation Filtering to Improve Search Quality (Priority: P2)

As a developer querying my memory, I want low-value discovery observations excluded by default so that search results return meaningful context instead of raw tool traces.

> As a developer, I want discovery tools (Read, Grep, Glob, WebFetch, WebSearch, NotebookRead) excluded from memory storage so that search results contain actionable context.

**Why this priority**: Improves search quality and reduces storage volume. Secondary to the commit fix because even filtered observations would still bloat the file without deferred commits.

**Independent Test**: Run the post-tool-use hook with various tool names and verify that only allowed tools produce stored observations.

**Acceptance Scenarios**:
1. **Given** the default configuration, **When** a `Read` tool use fires the post-tool-use hook, **Then** no observation is stored in memory.
2. **Given** the default configuration, **When** an `Edit` tool use fires the post-tool-use hook, **Then** the observation is stored normally.
3. **Given** the default configuration, **When** a `Bash` tool use fires the post-tool-use hook, **Then** the observation is stored normally.
4. **Given** the default configuration, **When** the stop hook fires, **Then** the session summary is always stored regardless of filter settings.

---

### User Story 3 — File Size Guard Removal (Priority: P3)

As a developer with a large memory file, I want no hard-coded file size limit so that my memory system works regardless of file size.

> As a developer, I want the `FileTooLarge` size guard removed so that large memory files are not artificially rejected.

**Why this priority**: Already implemented on main. Included for spec completeness and traceability.

**Independent Test**: Validate that a file larger than 100MB passes file validation without error.

**Acceptance Scenarios**:
1. **Given** a memory file of 150MB, **When** file validation runs, **Then** it succeeds without error.
2. **Given** a memory file of 150MB, **When** read-only validation runs, **Then** it succeeds without error.

---

## Assumptions & Risks 🟡 `@human-review`

### Assumptions
- [A-1] memvid-core's `commit()` call is the primary source of per-observation overhead (~280KB per commit), and batching multiple `put()` calls before a single `commit()` will reduce this overhead proportionally.
- [A-2] Session duration is bounded such that buffering observations in memory (with auto-flush at 500 or 10MB) will not cause meaningful memory pressure on typical developer machines.
- [A-3] Loss of uncommitted observations on crash is an acceptable trade-off for the file size reduction gained by deferred commits.
- [A-4] The four allowed tools (`Edit`, `Write`, `NotebookEdit`, `Bash`) capture the meaningful mutation events; discovery tools produce low search value.

### Risks

| ID | Risk | Likelihood | Impact | Mitigation |
|----|------|------------|--------|------------|
| R-1 | Crash before flush loses all session observations | Medium | Medium | Accepted trade-off; auto-flush threshold limits max loss to 500 observations; existing file remains uncorrupted |
| R-2 | Auto-flush threshold too high for memory-constrained environments | Low | Low | 10MB buffer cap provides hard memory bound; threshold can be lowered later if needed |
| R-3 | Filtering excludes a tool that produces high-value observations | Low | Medium | Allowed set covers all mutation tools; can be expanded in a future feature if demand arises |

---

## Feature Overview

### Flow Diagram 🟡 `@human-review`

```mermaid
flowchart TD
    A[Post-Tool-Use Hook Fires] --> B{Tool in Allowed Set?}
    B -->|No| C[Skip — No Observation Stored]
    B -->|Yes| D[Dedup Check]
    D -->|Duplicate| C
    D -->|Unique| E["Mind::remember() — put() + buffer"]
    E --> F{Buffer at Threshold?}
    F -->|Yes| G["Auto-flush — commit() + clear buffer"]
    F -->|No| H[Continue Session]
    G --> H

    I[Stop Hook Fires] --> J["Mind::flush() — commit() remaining buffer"]
    J --> K["save_session_summary() — commit() summary"]
    K --> L[Session Complete]
```

### State Diagram 🟡 `@human-review`

```mermaid
stateDiagram-v2
    [*] --> Empty: Session starts
    Empty --> Buffering: remember() called
    Buffering --> Buffering: remember() called (below threshold)
    Buffering --> Flushing: flush() or threshold reached
    Flushing --> Empty: commit() succeeds, buffer cleared
    Empty --> [*]: Session ends (no-op flush)
    Buffering --> [*]: Session ends (flush then stop)
```

---

## Requirements

### Must Have (M) — MVP, launch blockers 🔴 `@human-required`
- [x] **M-1:** `Mind::remember()` shall buffer observations in memory without calling `commit()` on the backend. (FR-001)
- [x] **M-2:** A new `Mind::flush()` method shall commit all buffered observations to the backend in a single `commit()` call. (FR-002)
- [x] **M-3:** `flush()` shall be a no-op when no observations have been buffered since the last flush. (FR-003)
- [x] **M-4:** The stop hook shall call `flush()` to persist all buffered observations before generating the session summary. (FR-004)
- [x] **M-5:** The post-tool-use hook shall skip observation storage for tools not in the allowed set. (FR-005)
- [x] **M-6:** The default allowed tool set shall include: `Edit`, `Write`, `NotebookEdit`, `Bash`. (FR-006)
- [x] **M-7:** The default allowed tool set shall exclude: `Read`, `Grep`, `Glob`, `WebFetch`, `WebSearch`, `NotebookRead`. (FR-007)
- [x] **M-8:** Session summaries stored via `save_session_summary()` shall always be committed immediately (inside the stop hook after flush). (FR-008)
- [x] **M-9:** `flush()` shall acquire the cross-process file lock before committing. (FR-012)
- [x] **M-10:** Existing `.mv2` files shall remain readable without migration. (FR-010)
- [x] **M-11:** The dedup cache behavior shall remain unchanged — dedup checks happen before buffering. (FR-011)

### Should Have (S) — High value, not blocking 🔴 `@human-required`
- [x] **S-1:** `Mind::remember()` shall trigger an automatic `flush()` when the buffer reaches a size threshold (500 observations or 10MB), bounding memory pressure in long sessions. (FR-013)

### Could Have (C) — Nice to have, if time permits 🟡 `@human-review`
- [ ] **C-1:** Diagnostic logging (at TRACE level) of buffer size and flush events for operational visibility.

### Won't Have (W) — Explicitly deferred 🟡 `@human-review`
- [ ] **W-1:** User-configurable allowed tool set — *Reason: Hardcoded default is sufficient; no demand yet. Can be added later as a separate feature.*
- [ ] **W-2:** Compression of observation content before storage — *Reason: Orthogonal optimization; deferred to a future feature.*
- [ ] **W-3:** Recovery of uncommitted observations after crash — *Reason: Accepted trade-off; complexity outweighs benefit given auto-flush threshold limits max loss.*
- [ ] **W-4:** The `FileTooLarge` size guard removal (FR-009) — *Reason: Already implemented on main. Tracked here for traceability only.*

---

## Technical Constraints 🟡 `@human-review`

- **Language/Framework:** Rust stable, edition 2024, MSRV 1.85.0
- **Crates Modified:** `core` (Mind API: remember/flush), `hooks` (tool filtering, stop hook flush call)
- **Performance:** `flush()` must complete in under 2 seconds for 100 buffered observations (SC-004)
- **Compatibility:** Existing `.mv2` files must remain readable without migration; no changes to the memvid-core wire format
- **Dependencies:** memvid-core pinned at git rev `fbddef4`; no new external crate dependencies required
- **Memory:** Buffer capped at 500 observations or 10MB to bound memory usage
- **Concurrency:** Cross-process file lock (fs2) must be held during flush; concurrent sessions serialize at flush time

---

## Data Model 🟡 `@human-review`

```mermaid
erDiagram
    MIND ||--|| OBSERVATION_BUFFER : contains
    MIND ||--|| DEDUP_CACHE : uses
    MIND ||--o| MV2_FILE : "reads/writes"
    OBSERVATION_BUFFER {
        Vec observations "Pending observations"
        usize count "Number of buffered observations"
        usize byte_size "Approximate byte size of buffer"
    }
    DEDUP_CACHE {
        HashSet hashes "Previously seen observation hashes"
    }
    MV2_FILE {
        binary content "memvid-encoded observations"
    }
```

---

## Interface Contract 🟡 `@human-review`

```rust
// Modified Mind API (core crate)
impl Mind {
    /// Buffers an observation in memory. Calls put() on the backend but
    /// does NOT call commit(). Triggers auto-flush if buffer threshold reached.
    pub fn remember(&mut self, observation: Observation) -> Result<(), MindError>;

    /// Commits all buffered observations to the backend in a single commit().
    /// No-op if buffer is empty. Acquires cross-process file lock.
    pub fn flush(&mut self) -> Result<(), MindError>;
}

// Hook-level filtering (hooks crate)
const ALLOWED_TOOLS: &[&str] = &["Edit", "Write", "NotebookEdit", "Bash"];

/// Returns true if the tool name is in the allowed set for observation storage.
fn is_tool_allowed(tool_name: &str) -> bool;
```

---

## Evaluation Criteria 🟡 `@human-review`

| Criterion | Weight | Metric | Target | Notes |
|-----------|--------|--------|--------|-------|
| File Size Reduction | Critical | Size increase per 50 observations | <1MB (vs ~14MB today) | SC-001 |
| Observation Noise Reduction | High | % of stored observations that are discovery traces | <10% (vs ~52% today) | SC-002 |
| Flush Performance | High | flush() latency for 100 observations | <2 seconds | SC-004 |
| Backward Compatibility | Critical | Existing test pass rate | 100% | SC-003 |
| Memory Bound | Medium | Max buffer memory usage | ≤10MB | Auto-flush threshold |

---

## Tool/Approach Candidates 🟡 `@human-review`

| Option | Description | Pros | Cons |
|--------|-------------|------|------|
| A: In-memory Vec buffer with threshold flush | Buffer observations in a `Vec`, flush on session end or threshold | Simple, no new dependencies, bounded memory | Crash loses buffered observations |
| B: Write-ahead log (WAL) to disk | Write observations to a temp file, replay into memvid on flush | Crash recovery possible | Adds complexity, new I/O path, marginal benefit given auto-flush |

### Selected Approach 🔴 `@human-required`
> **Decision:** Option A — In-memory Vec buffer with threshold flush
> **Rationale:** Simplicity and no new dependencies. The auto-flush threshold (500 obs / 10MB) limits max crash loss to a bounded amount, making WAL complexity unjustified. Aligns with the project's principle of minimal complexity.

---

## Acceptance Criteria 🟡 `@human-review`

| AC ID | Requirement | User Story | Given | When | Then |
|-------|-------------|------------|-------|------|------|
| AC-1 | M-1 | US-1 | A session is active | `remember()` is called | Observation is buffered in memory; no `commit()` is called |
| AC-2 | M-2 | US-1 | Buffer has 10 observations | `flush()` is called | All 10 observations are committed in a single `commit()` call |
| AC-3 | M-3 | US-1 | Buffer is empty | `flush()` is called | No `commit()` occurs; method returns Ok |
| AC-4 | M-4 | US-1 | Session has buffered observations | Stop hook fires | `flush()` is called before session summary generation |
| AC-5 | M-5, M-7 | US-2 | Default config | `Read` tool fires post-tool-use hook | No observation is stored |
| AC-6 | M-5, M-6 | US-2 | Default config | `Edit` tool fires post-tool-use hook | Observation is stored normally |
| AC-7 | M-5, M-6 | US-2 | Default config | `Bash` tool fires post-tool-use hook | Observation is stored normally |
| AC-8 | M-8 | US-2 | Session ending | Stop hook fires | Session summary is always stored regardless of filter settings |
| AC-9 | M-9 | US-1 | Concurrent sessions exist | `flush()` is called | Cross-process file lock is acquired before `commit()` |
| AC-10 | M-10 | US-1 | Existing `.mv2` file from prior version | File is opened | All existing observations remain readable |
| AC-11 | M-11 | US-1 | Duplicate observation submitted | `remember()` is called | Dedup cache rejects it before buffering |
| AC-12 | S-1 | US-1 | Buffer has 500 observations | 501st `remember()` is called | Auto-flush commits buffered 500 before buffering the new one |

### Edge Cases 🟢 `@llm-autonomous`
- [x] **EC-1:** (M-2) When session crashes before `flush()`, then uncommitted observations are lost but existing `.mv2` file remains uncorrupted.
- [x] **EC-2:** (M-3) When `flush()` is called with zero pending observations, then it succeeds as a no-op without calling `commit()`.
- [x] **EC-3:** (M-1) When `remember()` is called on a read-only Mind, then it returns an error before attempting to buffer.
- [x] **EC-4:** (M-11) When the dedup cache rejects an observation, then it is not buffered.
- [x] **EC-5:** (M-9) When concurrent sessions write to the same `.mv2`, then the cross-process file lock serializes flushes.
- [x] **EC-6:** (M-5) When an unknown/new tool name fires a post-tool-use hook, then it is treated as not in the allowed set and skipped.
- [x] **EC-7:** (S-1) When the buffer reaches the auto-flush threshold mid-session, then `remember()` triggers flush before buffering the new observation.

---

## Dependencies 🟡 `@human-review`

```mermaid
graph LR
    subgraph This Feature
        A[013-memory-commit-optimization]
    end
    subgraph Requires
        B[003-core-memory-engine] --> A
        C[006-claude-code-hooks] --> A
    end
    subgraph Blocks
        A --> D[Future: configurable tool filtering]
    end
```

- **Requires:** 003-core-memory-engine (Mind API), 006-claude-code-hooks (hook dispatch)
- **Blocks:** None critical; future configurable filtering would build on this
- **External:** memvid-core (pinned rev `fbddef4`)

---

## Security Considerations 🟡 `@human-review`

| Aspect | Assessment | Notes |
|--------|------------|-------|
| Internet Exposure | No | All operations are local filesystem only |
| Sensitive Data | No | Observation content is unchanged; no new data classification |
| Authentication Required | No | Local CLI tool, no auth boundary |
| Security Review Required | No | No new attack surface; changes are internal buffering logic and tool name filtering against a hardcoded allowlist |

---

## Implementation Guidance 🟢 `@llm-autonomous`

### Suggested Approach
1. Modify `Mind::remember()` in the `core` crate to `put()` without `commit()`, appending to an internal `Vec<Observation>` buffer with size tracking.
2. Add `Mind::flush()` that calls `commit()` once if buffer is non-empty, then clears the buffer.
3. Add auto-flush check in `remember()` — if buffer count >= 500 or byte size >= 10MB, call `flush()` before the new `put()`.
4. In the `hooks` crate, add `ALLOWED_TOOLS` constant and `is_tool_allowed()` check in the post-tool-use hook path.
5. In the stop hook handler, call `flush()` before `save_session_summary()`.

### Anti-patterns to Avoid
- Do not add a write-ahead log or disk-based buffer — the in-memory approach is sufficient given the auto-flush threshold.
- Do not make the allowed tool set configurable — hardcoded constant per clarification decision.
- Do not change the dedup cache algorithm or timing — dedup checks must remain before buffering.
- Do not log observation content at INFO or above — project principle.

### Reference Examples
- Existing `Mind::remember()` implementation in `crates/core/` for current put+commit pattern
- Existing hook dispatch in `crates/hooks/` for tool name access

---

## Spike Tasks 🟡 `@human-review`

- [x] **Spike-1:** Verify that memvid-core supports multiple `put()` calls followed by a single `commit()` — confirmed by existing API contract.

---

## Success Metrics 🔴 `@human-required`

| Metric | Baseline | Target | Measurement Method |
|--------|----------|--------|-------------------|
| File size per 50 observations | ~14MB (280KB × 50 commits) | <1MB (single commit) | Automated test measuring `.mv2` size delta |
| Discovery observation ratio | ~52% (182/352) | <10% | Count stored observations by tool type in test |
| Existing test pass rate | 100% | 100% | `cargo test` |
| Flush latency (100 observations) | N/A | <2 seconds | Benchmark test |

### Technical Verification 🟢 `@llm-autonomous`

| Metric | Target | Verification Method |
|--------|--------|---------------------|
| Test coverage for Must Have ACs | >90% | `cargo test` + coverage report |
| No Critical/High security findings | 0 | No new attack surface |
| Clippy warnings | 0 | `cargo clippy -- -D warnings` |
| Format compliance | Pass | `cargo fmt --check` |

---

## Definition of Ready 🔴 `@human-required`

### Readiness Checklist
- [x] Problem statement reviewed and validated by stakeholder
- [x] All Must Have requirements have acceptance criteria
- [x] Technical constraints are explicit and agreed
- [x] Dependencies identified and owners confirmed
- [x] Security review completed (or N/A documented with justification)
- [x] No open questions blocking implementation

### Sign-off

| Role | Name | Date | Decision |
|------|------|------|----------|
| Product Owner | bluby | 2026-03-18 | Ready |

---

## Changelog ⚪ `@auto`

| Version | Date | Author | Changes |
|---------|------|--------|---------|
| 0.1 | 2026-03-18 | Claude | Initial draft from spec.md with clarifications |

---

## Decision Log 🟡 `@human-review`

| Date | Decision | Rationale | Alternatives Considered |
|------|----------|-----------|------------------------|
| 2026-03-17 | Auto-flush at threshold (500 obs / 10MB) | Bound memory usage in long sessions | No limit (rejected: unbounded memory risk) |
| 2026-03-17 | Hardcoded allowed tool set only | Simplicity; no demand for configurability | Config file override (rejected: premature complexity) |
| 2026-03-18 | In-memory Vec buffer (no WAL) | Simplicity; auto-flush limits crash loss | Write-ahead log (rejected: complexity not justified) |

---

## Open Questions 🟡 `@human-review`

No open questions — all critical ambiguities resolved during clarification.

---

## Review Checklist 🟢 `@llm-autonomous`

Before marking as Approved:
- [x] All requirements have unique IDs (M-1 through M-11, S-1, C-1, W-1 through W-4)
- [x] All Must Have requirements have linked acceptance criteria
- [x] User stories are prioritized and independently testable
- [x] Acceptance criteria reference both requirement IDs and user stories
- [x] Glossary terms are used consistently throughout
- [x] Diagrams use terminology from Glossary
- [x] Security considerations documented (N/A justified — local-only, no new attack surface)
- [x] Definition of Ready checklist is complete
- [x] No open questions blocking implementation

---

## Human Review Required

The following sections need human review or input:

- [x] Background (@human-required) - Verify business context
- [x] Problem Statement (@human-required) - Validate problem framing
- [x] User Stories (@human-required) - Confirm priorities and acceptance scenarios
- [x] Must Have Requirements (@human-required) - Validate MVP scope
- [x] Should Have Requirements (@human-required) - Confirm priority
- [x] Selected Approach (@human-required) - Decision needed
- [x] Success Metrics (@human-required) - Define targets
- [x] Definition of Ready (@human-required) - Complete readiness checklist
- [x] All @human-review sections - Review LLM-drafted content
