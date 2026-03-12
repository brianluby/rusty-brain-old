# Tasks: OpenCode Plugin Adapter

**Input**: Design documents from `/specs/008-opencode-plugin/`
**Prerequisites**: plan.md (required), spec.md (required for user stories), prd.md, ar.md, sec.md, research.md, data-model.md, contracts/

**Tests**: Rust tests complete (70+ tests, Constitution V). JS wrapper pending manual verification (T045 deferred to user).

**Organization**: Tasks grouped by user story for independent implementation and testing.

**Status**: **ALL PHASES COMPLETE**. Rust implementation (Phases 1–9), JS/TS wrapper plugin (Phases 10–11), spec artifact updates (Phase 12), and verification (Phase 13) are done. T045 (manual OpenCode verification) deferred to user.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: Which user story this task belongs to (US1–US6)
- Exact file paths included in all descriptions

## Path Conventions

- **Library crate**: `crates/opencode/src/` (handler logic, no I/O)
- **CLI binary**: `crates/cli/src/` (stdin/stdout I/O, subcommand dispatch)
- **Tests**: `crates/opencode/tests/` (unit + integration)
- **JS/TS wrapper**: `plugin/` (OpenCode in-process plugin)

---

## Phase 1: Setup ✅

**Purpose**: Configure workspace dependencies and module structure

- [x] T001 Configure `crates/opencode/Cargo.toml` with workspace dependencies (core, types, platforms, compression, serde, serde_json, tracing, chrono, tempfile; dev: tempfile also used for test scaffolding) and set up module declarations in `crates/opencode/src/lib.rs`. Note: `tempfile` is a regular dependency because the sidecar `save()` function uses `NamedTempFile` for atomic writes (research.md R2).
- [x] T002 [P] Add `opencode = { path = "../opencode" }` dependency to `crates/cli/Cargo.toml`

---

## Phase 2: Foundational (Types + Sidecar + Fail-Open) ✅

**Purpose**: Shared types, sidecar state management, and fail-open infrastructure used by ALL user stories

- [x] T003 Implement `MindToolInput`, `MindToolOutput`, `SidecarState`, `VALID_MODES`, and `MAX_DEDUP_ENTRIES` per contracts/types.rs in `crates/opencode/src/types.rs`
- [x] T004 Write sidecar unit tests in `crates/opencode/tests/sidecar_test.rs`
- [x] T005 Write fail-open unit tests in `crates/opencode/tests/failopen_test.rs`
- [x] T006 Implement sidecar module per contracts/sidecar_api.rs in `crates/opencode/src/sidecar.rs`
- [x] T007 Implement fail-open wrappers and public module re-exports in `crates/opencode/src/lib.rs`

---

## Phase 3: User Story 1 — Context Injection in Chat (Priority: P1) ✅

- [x] T008 [US1] Write chat hook unit tests in `crates/opencode/tests/chat_hook_test.rs`
- [x] T009 [US1] Implement `handle_chat_hook` in `crates/opencode/src/chat_hook.rs`

---

## Phase 4: User Story 2 — Tool Observation Capture (Priority: P1) ✅

- [x] T010 [US2] Write tool hook unit tests in `crates/opencode/tests/tool_hook_test.rs`
- [x] T011 [US2] Implement `handle_tool_hook` in `crates/opencode/src/tool_hook.rs`

---

## Phase 5: User Story 3 — Native Mind Tool (Priority: P1) ✅

- [x] T012 [US3] Write mind tool unit tests in `crates/opencode/tests/mind_tool_test.rs`
- [x] T013 [US3] Implement `handle_mind_tool` in `crates/opencode/src/mind_tool.rs`

---

## Phase 6: User Story 4 — Session Cleanup (Priority: P2) ✅

- [x] T014 [US4] Write session cleanup unit tests in `crates/opencode/tests/session_cleanup_test.rs`
- [x] T015 [US4] Implement `handle_session_cleanup` in `crates/opencode/src/session_cleanup.rs`

---

## Phase 7: User Story 5 — Plugin Registration (Priority: P2) ✅ (Rust side)

- [x] T016 [US5] ~~Create plugin manifest file at `plugin-manifest.json`~~ **SUPERSEDED**: OpenCode uses JS/TS wrapper modules, not manifest files. `plugin-manifest.json` can be removed. Replaced by T027–T032 (JS/TS wrapper plugin).

---

## Phase 8: User Story 6 — Orphaned Sidecar Cleanup (Priority: P3) ✅

- [x] T017 [US6] Write orphan cleanup unit tests in `crates/opencode/tests/sidecar_test.rs`
- [x] T018 [US6] Implement `cleanup_stale` in `crates/opencode/src/sidecar.rs`

---

## Phase 9: CLI Integration & Rust Polish ✅

- [x] T019 [P] Add `Opencode` subcommands to CLI in `crates/cli/src/args.rs`
- [x] T020 Create OpenCode subcommand handlers in `crates/cli/src/opencode_cmd.rs`
- [x] T021 Extend main dispatch in `crates/cli/src/main.rs`
- [x] T022 [P] Write SEC-3 logging audit tests in `crates/opencode/tests/logging_test.rs`
- [x] T023 [P] Write performance benchmark tests in `crates/opencode/tests/perf_test.rs`
- [x] T024 Run `cargo clippy --workspace -- -D warnings` — zero warnings
- [x] T025 Run `cargo fmt --check` — formatted
- [x] T026 Run quickstart.md manual verification — structured JSON output verified

---

## Phase 10: JS/TS Wrapper — Setup & Foundational (NEW)

**Purpose**: Create the JS/TS wrapper project scaffold and shared utilities that ALL hook implementations depend on

**⚠️ CRITICAL**: No JS wrapper hook implementation can begin until this phase is complete

- [x] T027 Create `plugin/package.json` with name `rusty-brain-opencode`, version `0.1.0`, type `module`, main `rusty-brain.ts`, and `@opencode-ai/plugin` as dependency in `plugin/package.json`
- [x] T028 [P] Create TypeScript config with strict mode, ESNext target, NodeNext module resolution, and `plugin/` as rootDir in `plugin/tsconfig.json`
- [x] T029 [US5] Implement binary path resolution in `plugin/rusty-brain.ts`: check `PATH` for `rusty-brain` via `which`/`command -v`, fall back to `~/.cargo/bin/rusty-brain`; log warning via `console.warn()` if not found; export resolved path for use by all hooks
- [x] T030 [US5] Implement `shellOut(subcommand: string, stdinData: string, cwd: string): Promise<any | null>` helper in `plugin/rusty-brain.ts`: spawn `rusty-brain opencode <subcommand>` via `execFile` from `child_process` (never `exec`, to prevent shell injection); capture stdout JSON, wrap in try/catch for fail-open (log error via `console.warn()`, return null), set CWD from plugin context
- [x] T031 [US5] Implement in-memory dedup data structures in `plugin/rusty-brain.ts`: `dedupCache: Map<string, Set<string>>` (session-keyed hash sets), `sessionMeta: Map<string, { observationCount: number, createdAt: Date }>`, `computeHash(toolName: string, summary: string): string` function, `isDuplicate(sessionId: string, toolName: string, summary: string): boolean` with 1024-entry FIFO eviction per session (oldest-first, no promotion)
- [x] T032 [US5] Wire up plugin's default export with Plugin type from `@opencode-ai/plugin`: hooks object with `experimental.chat.system.transform`, `tool.execute.after`, `event` handlers, and `tool` with mind tool; export as default in `plugin/rusty-brain.ts`

**Checkpoint**: Plugin scaffold loads in OpenCode with no-op hooks — verify manually by placing in `.opencode/plugins/`

---

## Phase 11: JS/TS Wrapper — User Story Hooks (NEW)

**Purpose**: Implement all hook routing in the JS wrapper, bridging OpenCode events to CLI subcommands

**Dependencies**: Phase 10 must be complete (binary resolution, shellOut helper, dedup structures, plugin skeleton)

### US1 — Chat Hook (Context Injection)

- [x] T033 [US1] Implement `experimental.chat.system.transform` hook in `plugin/rusty-brain.ts`: extract `input.sessionID` and user message text from hook input, serialize as HookInput JSON (with `session_id`, `cwd` from plugin `directory`, `hook_event_name: "chat"`), shell out to `rusty-brain opencode chat-hook`, parse HookOutput; if `systemMessage` present, append to system prompt via output transform; fail-open on error (return unmodified prompt)

### US2 — Tool Hook (Observation Capture with In-Memory Dedup)

- [x] T034 [US2] Implement `tool.execute.after` hook in `plugin/rusty-brain.ts`: extract `input.sessionID`, tool name from `input.tool.name`, and tool output summary; call `isDuplicate(sessionId, toolName, summary)` — if duplicate, return early (skip CLI call); if new: serialize HookInput JSON with `tool_name`, `tool_input`, `tool_response` fields, shell out to `rusty-brain opencode tool-hook`, increment `sessionMeta[sessionId].observationCount`; fail-open on all errors

### US3 — Native Mind Tool

- [x] T035 [US3] Register custom `mind` tool via `tool()` API from `@opencode-ai/plugin` in `plugin/rusty-brain.ts`: name `mind`, description "Search, query, and manage persistent project memory", args schema `{ mode: z.enum(["search", "ask", "recent", "stats", "remember"]), query: z.string().optional(), content: z.string().optional(), limit: z.number().optional() }`; execute handler serializes MindToolInput JSON, shells out to `rusty-brain opencode mind`, returns parsed MindToolOutput; on error returns `{ success: false, error: "internal error" }`

### US4 — Session Cleanup

- [x] T036 [US4] Implement `event` hook handler for `session.deleted` event in `plugin/rusty-brain.ts`: extract `event.session_id`, build cleanup input JSON with session ID and observation count from `sessionMeta`, shell out to `rusty-brain opencode session-cleanup` with CWD; on completion, delete session from `dedupCache` and `sessionMeta`; fail-open on errors

### US6 — Orphaned Sidecar Cleanup

- [x] T037 [US6] Implement `event` hook handler for `session.created` event in `plugin/rusty-brain.ts`: extract `event.session_id`, shell out to `rusty-brain opencode session-start` with session ID and CWD to trigger Rust-side orphan cleanup; initialize `sessionMeta` entry for new session with `{ observationCount: 0, createdAt: new Date() }`; fail-open on errors

**Checkpoint**: All hooks route to CLI subcommands — chat injects context, tool captures observations with dedup, mind tool responds to all 5 modes, session lifecycle handled

---

## Phase 12: Spec Artifact Updates (NEW)

**Purpose**: Align PRD, AR, research, and data-model with the JS wrapper pattern discovered during 2026-03-11 clarification session

- [x] T038 [P] Update `specs/008-opencode-plugin/prd.md`: update A-4 from "binary subprocess" to "JS/TS wrapper + CLI shell-out"; update M-8 from "manifest file" to "JS/TS wrapper module"; mark Q1/Q2 as resolved with 2026-03-11 answers; update Data Model section (PLUGIN_MANIFEST → PLUGIN_WRAPPER with JS module fields); update Tool/Approach table to show "JS/TS wrapper + CLI shell-out" as selected; add 2026-03-11 decisions to Decision Log (JS wrapper, in-memory dedup, native session IDs, metadata-only sidecar); update M-4 dedup description to note in-memory JS dedup as primary mechanism
- [x] T039 [P] Update `specs/008-opencode-plugin/ar.md`: update Summary Decision to include JS wrapper layer; update TL;DR to mention two-layer architecture (JS wrapper + Rust library); update Problem Space to note OpenCode plugins are JS/TS modules (not subprocess); add JS Wrapper Plugin component to Component Overview table; update Architecture Diagram to show JS wrapper between OpenCode and CLI; update Data Flow sequences to show JS wrapper → CLI shell-out; mark Q1 as resolved (no manifest, JS plugin); add JS wrapper to Implementation Order (steps 9-10); update M-8 in Driving Requirements from "manifest file" to "JS/TS wrapper module"
- [x] T040 [P] Update `specs/008-opencode-plugin/research.md`: update R1 from "subprocess-per-event assumed" to "JS wrapper confirmed via OpenCode documentation research 2026-03-11"; update R7 to note OpenCode provides session IDs natively via `input.sessionID` / `event.session_id`; add R9 section documenting JS wrapper dedup architecture (in-memory `Map<string, Set<string>>`, 1024-entry FIFO, hash computation in JS, sidecar retains metadata only)
- [x] T041 [P] Update `specs/008-opencode-plugin/data-model.md`: update Plugin Manifest entity → Plugin Wrapper (JS/TS module) with fields (dedupCache, sessionMeta, binaryPath); annotate SidecarState.dedup_hashes as legacy field retained for backward compatibility (primary dedup in JS wrapper per R9); add JS wrapper in-memory state model (SessionMeta type: sessionId, createdAt, observationCount); update Entity Relationships diagram to include Plugin Wrapper; update lifecycle notes to reflect JS wrapper holds dedup state
- [x] T041b [P] Update `specs/008-opencode-plugin/sec.md`: update One-line Summary to reflect two-layer architecture (JS wrapper + CLI); update Exposure Points table to show JS wrapper in-process and CLI subprocess; update Attack Surface Diagram to show JS wrapper between OpenCode and CLI; update Data Inventory (Plugin Manifest → Plugin Wrapper, dedup hashes → in-memory); update Trust Boundaries to add JS wrapper in-process boundary; update SEC-4 to note sidecar contains metadata only (dedup in JS); add R6 risk for in-process JS code

---

## Phase 13: Final Verification (NEW)

**Purpose**: Validate everything works end-to-end — Rust quality gates + JS wrapper manual testing

- [x] T042 Run `cargo test --workspace` — 941 passed, 7 ignored. 2 pre-existing failures in `crates/hooks/tests/smart_install_test.rs` (unrelated to plugin). All opencode crate tests pass.
- [x] T043 [P] Run `cargo clippy --workspace -- -D warnings` — 1 pre-existing warning in `crates/platforms` (single_match_else, from PR #25). Plugin crate (`opencode`) is clean.
- [x] T044 [P] Run `cargo fmt --check` — formatting compliant
- [ ] T045 Manual verification: place `plugin/rusty-brain.ts` in `.opencode/plugins/`, verify OpenCode loads plugin without errors; test: (a) chat hook injects memory context into conversation, (b) tool hook captures observation and dedup prevents duplicate, (c) mind tool responds correctly to all 5 modes (search, ask, recent, stats, remember), (d) session cleanup generates summary on session delete, (e) session start triggers orphan cleanup
- [ ] T047 (POST-MVP) Add automated JS wrapper unit tests for `computeHash`, `isDuplicate`, `resolveBinaryPath`, and `shellOut` error paths. Constitution V deviation — JS wrapper currently has manual verification only. Target: pre-1.0 release.
- [ ] T048 (POST-MVP) SEC-5 code review: verify plugin does not store, log, or transmit API keys, tokens, or secrets found in tool output. Verification method: manual code review of `plugin/rusty-brain.ts` and `crates/opencode/src/tool_hook.rs`.
- [x] T046 Run `/speckit.analyze` — cross-artifact consistency check after spec updates (T038–T041). Result: 20 findings identified and remediated (0 CRITICAL, 6 HIGH, 10 MEDIUM, 4 LOW). All HIGH issues resolved via spec artifact updates.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Phases 1–9 (Rust)**: ✅ COMPLETE — no remaining work
- **Phase 10 (JS Setup)**: No dependencies — can start immediately
- **Phase 11 (JS Hooks)**: Depends on Phase 10 (shellOut helper, dedup structures, plugin skeleton)
- **Phase 12 (Spec Updates)**: ✅ COMPLETE — all spec artifacts aligned with JS wrapper pattern
- **Phase 13 (Verification)**: Depends on Phases 10–11 completing

### Phase 11 Internal Dependencies

All hook implementations (T033–T037) depend on Phase 10 completion. Within Phase 11:

- **T033 (US1 Chat Hook)**: Independent — no dependency on other hooks
- **T034 (US2 Tool Hook)**: Independent — uses dedup from Phase 10
- **T035 (US3 Mind Tool)**: Independent — uses shellOut from Phase 10
- **T036 (US4 Session Cleanup)**: Independent — uses sessionMeta from Phase 10
- **T037 (US6 Orphan Cleanup)**: Independent — uses shellOut from Phase 10

**Note**: All Phase 11 tasks modify `plugin/rusty-brain.ts`. While logically independent, they share a single file. Sequential execution within Phase 11 is recommended for a single developer. With multiple developers, use feature branches and merge.

### Parallel Opportunities

- T028 (tsconfig) can run in parallel with T027 (package.json)
- After Phase 10, all Phase 12 spec update tasks (T038–T041) can run in parallel with Phase 11 code tasks
- T043 and T044 can run in parallel (clippy and fmt)
- Phase 12 tasks (T038, T039, T040, T041) are all independent and can run in parallel with each other

### Implementation Guardrails (from AR — verify at each checkpoint)

**Rust (verified ✅)**:
- [x] No `deny_unknown_fields` on input structs (M-7)
- [x] No `get_mind()` singleton — `Mind::open(config)` per invocation
- [x] No memory content logged at INFO+ (Constitution IX, SEC-3)
- [x] No interactive prompts in library code (Constitution III)
- [x] No new external crates (Constitution XIII)
- [x] No stdin/stdout I/O in `crates/opencode` — I/O in `crates/cli` only
- [x] All handler entry points wrapped in fail-open (M-5)
- [x] Atomic writes for sidecar (Constitution VII)
- [x] `resolve_memory_path(cwd, "opencode", false)` for LegacyFirst (M-6)
- [x] `tracing::warn!` for all fail-open errors (Constitution XI)
- [x] Sidecar files with 0600 permissions (SEC-2)
- [x] Mind tool mode validated against `VALID_MODES` whitelist (SEC-8)

**JS/TS Wrapper (verified during Phase 11)**:
- [x] All shell-out calls wrapped in try/catch — fail-open, never throw (M-5)
- [x] Dedup check happens in-memory before CLI shell-out — no unnecessary subprocess for duplicates (R9)
- [x] Session IDs from OpenCode's native `input.sessionID` / `event.session_id` — no UUID generation
- [x] FIFO eviction at 1024 entries per session in dedupCache (M-4, oldest-first)
- [x] CWD passed from plugin context's `directory` property — not hardcoded
- [x] Errors logged via `console.warn()` — never surfaced to user (M-5)
- [x] No memory content logged in JS wrapper (Constitution IX)

---

## Parallel Example: Phases 10–11

```bash
# Phase 10 must complete first (plugin scaffold + utilities)

# Then Phase 11 — Implement all JS wrapper hooks sequentially in plugin/rusty-brain.ts (T033-T037)
# All Phase 11 tasks share a single file, so sequential execution is recommended

# Phase 12 (spec updates) is already COMPLETE
```

---

## Implementation Strategy

### MVP First (Phase 10 + US1 Chat Hook Only)

1. Complete Phase 10: JS Setup (T027–T032)
2. Implement T033: US1 Chat Hook routing
3. **STOP and VALIDATE**: OpenCode chat injects memory context from Rust CLI
4. This delivers the core value: memory-enhanced conversations in OpenCode

### Incremental Delivery

1. Phase 10 → Plugin loads in OpenCode (empty hooks)
2. T033 (US1 Chat Hook) → Context injection working → **MVP!**
3. T034 (US2 Tool Hook) → Observation capture with in-memory dedup → Read+Write loop complete
4. T035 (US3 Mind Tool) → Direct memory interaction → Full feature set
5. T036 (US4 Session Cleanup) → Session summaries on delete → Data quality
6. T037 (US6 Orphan Cleanup) → Self-healing sidecar cleanup → Robustness
7. Phase 12 (Spec Updates) → Documentation aligned → Ready for review
8. Phase 13 (Verification) → All gates pass → Ready for merge

### Suggested MVP Scope

**US1 (Chat Hook routing via JS wrapper)** delivers the core value proposition. A developer experiences memory-enhanced conversations in OpenCode with just the chat hook working. Add US2 next to enable the write path (observation capture).

---

## Summary

| Metric | Value |
|--------|-------|
| Total tasks | 49 (T001–T048 + T041b) |
| Completed | 46 (T001–T044, T046, T041b) |
| Remaining | 3 (T045 manual testing, T047 JS tests post-MVP, T048 SEC-5 code review post-MVP) |
| Tasks per user story | US1: 1 (T033), US2: 1 (T034), US3: 1 (T035), US4: 1 (T036), US5: 4 (T029–T032), US6: 1 (T037) |
| Parallel opportunities | Phase 12 (4 spec tasks) fully parallel with Phase 11 code; T043/T044 parallel |
| Independent test criteria | Each US verifiable via manual OpenCode testing |
| Suggested MVP scope | Phase 10 + T033 (US1 Chat Hook) |

---

## Notes

- All JS/TS code lives in a single file (`plugin/rusty-brain.ts`) — the wrapper is intentionally thin
- All memory logic remains in Rust (70+ tests); the JS wrapper only handles event routing, dedup, and shell-out
- Fail-open pattern: every shell-out wrapped in try/catch; errors logged, never thrown
- The Rust CLI (`rusty-brain opencode <subcommand>`) is complete and tested — JS wrapper just invokes it
- Dedup is in-memory in JS (fast, zero I/O); sidecar file stores only session metadata for cleanup
- Session IDs come from OpenCode natively via `input.sessionID` / `event.session_id`
- `plugin-manifest.json` (T016) is superseded by the JS/TS wrapper module — OpenCode discovers plugins from `.opencode/plugins/` directory, not manifest files
