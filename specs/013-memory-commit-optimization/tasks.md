# Tasks: Memory Commit Optimization

**Input**: Design documents from `/specs/013-memory-commit-optimization/`
**Prerequisites**: plan.md (required), spec.md, prd.md, ar.md, sec.md, data-model.md, contracts/

**Tests**: Included — constitution principle V (Test-First) is non-negotiable.

**Organization**: Tasks grouped by user story to enable independent implementation and testing.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story (US1, US2, US3)
- Exact file paths included in descriptions

---

## Phase 1: Setup

**Purpose**: Declare new modules and wire them into existing crate structure

- [x] T001 Create `crates/core/src/mind/buffer.rs` with module declaration and add `mod buffer;` to `crates/core/src/mind/mod.rs`
- [x] T002 [P] Create `crates/hooks/src/tool_filter.rs` with module declaration and add `mod tool_filter;` to `crates/hooks/src/lib.rs`

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: `ObservationBuffer` struct — both US1 and US2 depend on Mind having a buffer

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

### Tests for Foundation

> **Write these tests FIRST, ensure they FAIL before implementation**

- [x] T003 [P] Unit tests for `ObservationBuffer` in `crates/core/src/mind/buffer.rs`: test `new()` creates empty buffer, `push()` increments count and byte_size, `clear()` resets to zero, `is_empty()` and `len()` return correct values
- [x] T004 [P] Unit tests for `ObservationBuffer::should_flush()` threshold logic in `crates/core/src/mind/buffer.rs`: test returns false below threshold, true at exactly 500 count, true at exactly 10MB bytes, true when either threshold exceeded

### Implementation for Foundation

- [x] T005 Implement `ObservationBuffer` struct with `new()`, `push()`, `should_flush()`, `is_empty()`, `len()`, `clear()` in `crates/core/src/mind/buffer.rs` — constants `MAX_BUFFER_COUNT = 500`, `MAX_BUFFER_BYTES = 10 * 1024 * 1024`
- [x] T006 Add `buffer: ObservationBuffer` field to `Mind` struct in `crates/core/src/mind/mod.rs` and initialize in constructor

**Checkpoint**: `ObservationBuffer` fully tested and wired into `Mind`. `cargo test` passes.

---

## Phase 3: User Story 1 — Deferred Commit for Smaller Memory Files (Priority: P1) 🎯 MVP

**Goal**: `remember()` buffers without `commit()`; `flush()` commits all in one call; stop hook calls flush before session summary

**Independent Test**: Store multiple observations via `remember()`, call `flush()` once, verify only one `commit()` occurred and all observations are persisted

**PRD Requirements**: M-1, M-2, M-3, M-4, M-8, M-9, M-10, M-11, S-1
**SEC Requirements**: SEC-2, SEC-4, SEC-5

### Tests for User Story 1

> **Write these tests FIRST, ensure they FAIL before implementation**

- [x] T007 [P] [US1] Unit test for `Mind::remember()` in `crates/core/src/mind/write.rs` tests: verify `remember()` calls `backend.put()` but NOT `backend.commit()`, and buffer count increments (M-1)
- [x] T008 [P] [US1] Unit test for `Mind::flush()` in `crates/core/src/mind/write.rs` tests: verify `flush()` calls `backend.commit()` exactly once when buffer is non-empty, and buffer is cleared after success (M-2, SEC-2)
- [x] T009 [P] [US1] Unit test for `Mind::flush()` no-op in `crates/core/src/mind/write.rs` tests: verify `flush()` does NOT call `commit()` when buffer is empty (M-3)
- [x] T010 [P] [US1] Unit test for `Mind::flush()` failure handling in `crates/core/src/mind/write.rs` tests: verify buffer is NOT cleared when `commit()` fails, allowing retry (SEC-5)
- [x] T011 [P] [US1] Unit test for auto-flush threshold in `crates/core/src/mind/write.rs` tests: verify `remember()` triggers `flush()` when buffer reaches 500 observations (S-1)
- [x] T012 [P] [US1] Unit test for `save_session_summary()` in `crates/core/src/mind/write.rs` tests: verify it calls `put()` + `commit()` directly, bypassing the buffer (M-8)

### Implementation for User Story 1

- [x] T013 [US1] Modify `Mind::remember()` in `crates/core/src/mind/write.rs`: remove `backend.commit()` call, add `self.buffer.push(content_byte_size)` after `backend.put()`, add auto-flush check via `self.buffer.should_flush()` (M-1, S-1)
- [x] T014 [US1] Implement `Mind::flush()` in `crates/core/src/mind/write.rs`: check `buffer.is_empty()` → no-op; otherwise acquire file lock via `with_lock()`, call `backend.commit()`, call `buffer.clear()` only on success (M-2, M-3, M-9, SEC-4)
- [x] T015 [US1] Modify `Mind::save_session_summary()` in `crates/core/src/mind/write.rs`: ensure it calls `backend.put()` + `backend.commit()` directly within a lock scope, not via `remember()` buffer path (M-8)
- [x] T016 [US1] Modify stop hook in `crates/hooks/src/stop.rs`: replace `with_lock` wrapping multiple `remember()` + `save_session_summary()` calls with sequential `remember()` calls (no lock), then `mind.flush()`, then `mind.save_session_summary()` (M-4)
- [x] T017 [US1] Integration test in `crates/hooks/` tests: verify stop hook calls flush then save_session_summary in correct order, and total commit count is 2 (one flush + one summary) (M-4, M-8)

**Checkpoint**: `Mind::remember()` buffers without commit, `flush()` commits all at once, stop hook orchestrates correctly. `cargo test` passes. User Story 1 is independently functional.

---

## Phase 4: User Story 2 — Observation Filtering to Improve Search Quality (Priority: P2)

**Goal**: Post-tool-use hook gates observation storage via hardcoded `ALLOWED_TOOLS` constant — discovery tools are silently skipped

**Independent Test**: Call hook handler with various tool names and verify only `Edit`, `Write`, `NotebookEdit`, `Bash` produce stored observations

**PRD Requirements**: M-5, M-6, M-7
**SEC Requirements**: SEC-3

### Tests for User Story 2

> **Write these tests FIRST, ensure they FAIL before implementation**

- [x] T018 [P] [US2] Unit tests for `is_tool_allowed()` in `crates/hooks/src/tool_filter.rs` tests: verify returns true for `Edit`, `Write`, `NotebookEdit`, `Bash`; returns false for `Read`, `Grep`, `Glob`, `WebFetch`, `WebSearch`, `NotebookRead`; returns false for unknown tool names and empty string (M-5, M-6, M-7, SEC-3)

### Implementation for User Story 2

- [x] T019 [US2] Implement `ALLOWED_TOOLS` constant and `is_tool_allowed()` function in `crates/hooks/src/tool_filter.rs` using exact string comparison against the constant slice (M-5, M-6, M-7, SEC-3)
- [x] T020 [US2] Modify post-tool-use hook in `crates/hooks/src/post_tool_use.rs`: add `is_tool_allowed(tool_name)` check before the dedup check — return early (success, no observation stored) if tool is not allowed (M-5)
- [x] T021 [US2] Integration test in `crates/hooks/` tests: verify post-tool-use hook with `Read` tool produces no observation, `Edit` tool produces an observation, and stop hook session summary is always stored regardless of filter (M-5, M-6, M-7)

**Checkpoint**: Discovery tools filtered, mutation tools stored. `cargo test` passes. User Stories 1 AND 2 are independently functional.

---

## Phase 5: User Story 3 — File Size Guard Removal (Priority: P3)

**Goal**: Validate that the `FileTooLarge` size guard has been removed (already done on main)

**Independent Test**: Verify file validation succeeds for files > 100MB

**PRD Requirements**: M-10 (backward compatibility), W-4 (already implemented)

- [x] T022 [US3] Verify `FileTooLarge` guard status — guard still present in this branch; removal is tracked separately per PRD W-4 (Won't Have: already implemented on main). Not in scope for this feature.

**Checkpoint**: All three user stories verified.

---

## Phase 6: Polish & Cross-Cutting Concerns

**Purpose**: Quality gates, security verification, observability

- [x] T023 [P] E2E test: store 50 observations via `remember()` + `flush()`, measure `.mv2` file size delta and assert <1MB increase (SC-001) in `crates/core/` tests
- [x] T024 [P] Validation test: store observations with mixed tool types (allowed + disallowed), verify >=50% are filtered by `ALLOWED_TOOLS` (SC-002) in `crates/hooks/` tests
- [x] T025 [P] Benchmark test: call `remember()` 100 times then `flush()`, assert total completion <2 seconds (SC-004) in `crates/core/` tests
- [x] T026 [P] Edge case test: call `remember()` N times without calling `flush()`, verify `.mv2` file remains uncorrupted — crash-safety validation per constitution VII (EC-1) in `crates/core/` tests
- [x] T027 [P] Add TRACE-level logging for flush events (observation count, byte size flushed) in `crates/core/src/mind/write.rs` using `tracing::trace!` (PRD C-1, AR Observability)
- [x] T028 [P] Add TRACE-level logging for tool filter skip events in `crates/hooks/src/post_tool_use.rs` using `tracing::trace!` (AR Observability)
- [x] T029 [P] Verify no observation content is logged at INFO or above — grep `crates/core/` and `crates/hooks/` for `tracing::info`, `tracing::warn`, `tracing::error` containing observation payloads (SEC-1)
- [x] T030 Run `cargo clippy -- -D warnings` and fix any new warnings in modified files
- [x] T031 Run `cargo fmt --check` and fix any formatting issues in modified files
- [x] T032 Run full `cargo test` suite and verify all existing tests still pass (SC-003)

**Checkpoint**: All quality gates and success criteria pass. Feature complete.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: No dependencies — can start immediately
- **Foundational (Phase 2)**: Depends on Setup (T001, T002) — BLOCKS all user stories
- **User Story 1 (Phase 3)**: Depends on Foundational (Phase 2) completion
- **User Story 2 (Phase 4)**: Depends on Foundational (Phase 2) completion — can run in parallel with US1
- **User Story 3 (Phase 5)**: No dependencies on other stories — can run anytime
- **Polish (Phase 6)**: Depends on all user stories being complete

### User Story Dependencies

- **User Story 1 (P1)**: Depends on Phase 2 only — no dependencies on other stories
- **User Story 2 (P2)**: Depends on Phase 2 only — independent of US1 (tool filter is in hooks crate, buffer is in core crate)
- **User Story 3 (P3)**: No dependencies — validation only (already implemented)

### Within Each User Story

- Tests MUST be written and FAIL before implementation (constitution V)
- Implementation tasks are sequentially ordered within each story
- Story complete before moving to Polish phase

### Parallel Opportunities

- T001 and T002 can run in parallel (different crates)
- T003 and T004 can run in parallel (separate test cases in same file)
- T007–T012 can ALL run in parallel (test stubs for US1)
- T018 can run in parallel with any US1 task (different crate)
- US1 and US2 implementation can run in parallel after Phase 2 (different crates)
- T023–T029 can all run in parallel (different files, independent tests/checks)

---

## Parallel Example: User Story 1

```bash
# Launch all US1 test stubs together:
Task: "T007 Unit test for Mind::remember() — no commit"
Task: "T008 Unit test for Mind::flush() — single commit"
Task: "T009 Unit test for Mind::flush() — no-op when empty"
Task: "T010 Unit test for Mind::flush() — buffer preserved on failure"
Task: "T011 Unit test for auto-flush threshold"
Task: "T012 Unit test for save_session_summary() — direct commit"
```

## Parallel Example: US1 + US2 in parallel

```bash
# After Phase 2 completes, both stories can start simultaneously:
# Agent A: US1 implementation (core crate)
Task: "T013 Modify Mind::remember() in crates/core/src/mind/write.rs"
Task: "T014 Implement Mind::flush() in crates/core/src/mind/write.rs"

# Agent B: US2 implementation (hooks crate)
Task: "T019 Implement ALLOWED_TOOLS in crates/hooks/src/tool_filter.rs"
Task: "T020 Modify post-tool-use hook in crates/hooks/src/post_tool_use.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Complete Phase 1: Setup (T001–T002)
2. Complete Phase 2: Foundational (T003–T006)
3. Complete Phase 3: User Story 1 (T007–T017)
4. **STOP and VALIDATE**: `cargo test` — all green, flush working
5. File size reduction achieved (SC-001)

### Incremental Delivery

1. Setup + Foundational → Buffer infrastructure ready
2. Add User Story 1 → Deferred commits working → 14x file size reduction (MVP!)
3. Add User Story 2 → Tool filtering working → 50%+ observation noise reduction
4. Add User Story 3 → Validate guard removal → Traceability complete
5. Polish → Quality gates pass → Feature complete

### Sequential Approach (Recommended for Single Agent)

1. Phase 1 → Phase 2 → Phase 3 (US1) → Phase 4 (US2) → Phase 5 (US3) → Phase 6
2. Total: 32 tasks
3. Tests written before implementation at each phase

---

## Notes

- [P] tasks = different files, no dependencies on incomplete tasks
- [Story] label maps task to specific user story for traceability
- Constitution V requires test-first — all test tasks precede implementation
- SEC requirements mapped to specific tasks: SEC-1 (T029), SEC-2 (T008), SEC-3 (T018/T019), SEC-4 (T014), SEC-5 (T010)
- All PRD Must Have requirements covered: M-1 (T013), M-2 (T014), M-3 (T009/T014), M-4 (T016), M-5 (T019/T020), M-6 (T019), M-7 (T019), M-8 (T015), M-9 (T014), M-10 (T022), M-11 (existing dedup unchanged)
- S-1 (T011/T013), C-1 (T027/T028)
- Success criteria: SC-001 (T023), SC-002 (T024), SC-003 (T032), SC-004 (T025)
- Edge cases: EC-1 crash safety (T026)
