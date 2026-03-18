# Implementation Plan: Memory Commit Optimization

**Branch**: `013-memory-commit-optimization` | **Date**: 2026-03-18 | **Spec**: [spec.md](spec.md)
**Input**: Feature specification from `/specs/013-memory-commit-optimization/spec.md`

## Summary

Replace per-observation `commit()` with deferred batch commits to eliminate ~280KB/observation overhead (140x size inflation). Add in-memory `ObservationBuffer` to `Mind` with threshold-based auto-flush (500 obs / 10MB). Gate observation storage in hooks crate via hardcoded `ALLOWED_TOOLS` constant to filter ~50% low-value discovery observations. Architecture: Option 1 from AR — in-memory Vec buffer, no WAL, no configurable tool sets.

## Technical Context

**Language/Version**: Rust stable, edition 2024, MSRV 1.85.0
**Primary Dependencies**: memvid-core (pinned git rev `fbddef4`), fs2 (file locking), clap 4, serde/serde_json, tracing
**Storage**: `.mv2` files via memvid-core on local filesystem
**Testing**: `cargo test` (unit + integration), `cargo clippy -- -D warnings`, `cargo fmt --check`
**Target Platform**: macOS, Linux (local CLI tool)
**Project Type**: Rust workspace with multiple crates
**Performance Goals**: `flush()` < 2 seconds for 100 buffered observations (SC-004)
**Constraints**: Buffer capped at 500 observations or 10MB; no new external dependencies; no `unsafe`
**Scale/Scope**: Typical session: 50-200 tool uses; long session: up to 500 before auto-flush

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Status | Notes |
|-----------|--------|-------|
| I. Crate-First | ✅ Pass | Changes in existing `core` and `hooks` crates; new files within existing modules |
| II. Rust-First | ✅ Pass | Stable Rust only; no `unsafe`; memvid isolated behind `MemvidBackend` trait |
| III. Agent-Friendly | ✅ Pass | No new agent-facing APIs; internal buffering change only |
| IV. Contract-First | ✅ Pass | Contracts defined in AR: `Mind::remember()`, `Mind::flush()`, `ALLOWED_TOOLS`, `is_tool_allowed()` |
| V. Test-First | ✅ Pass | TDD workflow: buffer unit tests → Mind method tests → hook integration tests → E2E file size test |
| VI. Complete Delivery | ✅ Pass | All 11 Must Have + 1 Should Have PRD requirements mapped to implementation tasks |
| VII. Memory Integrity | ✅ Pass | Buffer cleared only after successful `commit()`; crash leaves `.mv2` uncorrupted; lock held during commit |
| VIII. Performance | ✅ Pass | SC-004 measurable: flush <2s for 100 observations |
| IX. Security-First | ✅ Pass | SEC review completed (all Low); 5 SEC requirements mapped; no observation content in INFO+ logs |
| X. Error Handling | ✅ Pass | `MindError` with stable codes; commit failure preserves buffer for retry |
| XI. Observability | ✅ Pass | TRACE-level logging for buffer size and flush events |
| XII. Simplicity | ✅ Pass | Plain `Vec` + counter; no new frameworks or abstractions |
| XIII. Dependency | ✅ Pass | No new dependencies; all existing workspace crates |

**Gate result: PASS** — No violations. Proceeding to Phase 0.

## Project Structure

### Documentation (this feature)

```text
specs/013-memory-commit-optimization/
├── spec.md              # Feature specification with clarifications
├── prd.md               # Product requirements (MoSCoW, user stories, ACs)
├── ar.md                # Architecture review (Option 1: in-memory buffer)
├── sec.md               # Security review (Low risk)
├── plan.md              # This file
├── research.md          # Phase 0: research findings
├── data-model.md        # Phase 1: data model
├── contracts/           # Phase 1: interface contracts
│   └── mind-api.rs      # Mind::remember(), Mind::flush() signatures
└── tasks.md             # Phase 2: implementation tasks (via /speckit.tasks)
```

### Source Code (repository root)

```text
crates/core/src/mind/
├── mod.rs               # Mind struct definition (MODIFY: add buffer field)
├── write.rs             # remember(), flush(), save_session_summary() (MODIFY)
├── buffer.rs            # ObservationBuffer struct (NEW)
├── locking.rs           # with_lock() (NO CHANGE)
├── read.rs              # search/recall (NO CHANGE)
├── lifecycle.rs         # open/close (NO CHANGE)
└── stats.rs             # statistics (NO CHANGE)

crates/hooks/src/
├── tool_filter.rs       # ALLOWED_TOOLS, is_tool_allowed() (NEW)
├── post_tool_use.rs     # Add is_tool_allowed() gate (MODIFY)
├── stop.rs              # Call flush() before save_session_summary() (MODIFY)
├── dispatch.rs          # (NO CHANGE)
├── dedup.rs             # (NO CHANGE)
└── ... (other files)    # (NO CHANGE)
```

**Structure Decision**: Existing Rust workspace crate layout. Two new files (`buffer.rs`, `tool_filter.rs`) added within existing crate modules. No new crates.

## Complexity Tracking

No constitution violations — table not needed.
