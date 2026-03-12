# Research: OpenCode Plugin Adapter

**Feature**: 008-opencode-plugin | **Date**: 2026-03-03 | **Updated**: 2026-03-11

This document resolves all NEEDS CLARIFICATION items from the Technical Context and documents research findings for key design decisions.

---

## R1: OpenCode Plugin Protocol (RESOLVED 2026-03-11)

**Decision**: JS/TS wrapper plugin in `.opencode/plugins/` that shells out to `rusty-brain opencode <subcommand>` for memory operations.

**Rationale**: Research confirmed that OpenCode plugins are **JS/TS modules loaded in-process**, not binary subprocesses. Plugins are discovered from `.opencode/plugins/` (project-level) or `~/.config/opencode/plugins/` (global), or loaded from npm. The plugin receives a context object with `project`, `client`, `$` (Bun shell), `directory`, and `worktree` properties. Available hooks include `tool.execute.before/after`, `experimental.chat.system.transform`, `event` (session lifecycle), `stop`, and custom `tool()` registration.

The thin JS/TS wrapper approach keeps all memory logic in Rust (the existing CLI binary) while adapting to OpenCode's actual plugin protocol. The wrapper handles event routing, in-memory dedup, and OpenCode API integration; heavy operations shell out to `rusty-brain opencode <subcommand>`.

**Key OpenCode Plugin API**:
- **Event hook**: `event: async ({ event }) => { ... }` — session lifecycle (session.created, session.deleted)
- **Tool hooks**: `tool.execute.after: async (input, output) => { ... }` — post-tool observation capture
- **System prompt**: `experimental.chat.system.transform: async (input, output) => { ... }` — context injection
- **Custom tools**: `tool({ description, args, execute })` — native mind tool
- **Session ID**: Available as `input.sessionID` or `event.session_id`
- **Shell execution**: `execFile('rusty-brain', ['opencode', 'chat-hook'], ...)` via `node:child_process` (see R10 for rationale)

**Alternatives Considered**:
- Pure subprocess (original assumption): Not viable — OpenCode expects JS/TS modules, not binary subprocesses
- WASM compilation: Rejected — complex build pipeline, Bun shell API not available in WASM
- Full TypeScript rewrite: Rejected — duplicates Rust logic, loses existing test coverage and memvid integration
- Long-lived daemon process: Rejected — unnecessary; OpenCode's plugin is already long-lived in-process

**Spike-1 Status**: RESOLVED — no spike needed; protocol confirmed via OpenCode documentation.

---

## R2: Sidecar File Management

**Decision**: JSON sidecar file at `.opencode/session-<id>.json` with atomic writes (temp file + rename) and 0600 permissions.

**Rationale**: The Rust CLI is invoked as a subprocess per event; session metadata (observation count, timestamps) must persist across invocations for session cleanup. A sidecar file is the simplest approach. Dedup state is now held in-memory by the JS wrapper (see R9) — the sidecar no longer stores dedup hashes. Atomic writes prevent corruption if the process crashes mid-write. 0600 permissions match the memory file security posture (SEC-2).

**Implementation Details**:
- **Write path**: Serialize to temp file in same directory (`.opencode/.tmp-<random>`), then `std::fs::rename()` to target path. Rename is atomic on POSIX filesystems.
- **Read path**: `std::fs::read_to_string()` → `serde_json::from_str()`. On deserialization failure, delete corrupt file and create fresh state (WARN trace).
- **Directory creation**: `std::fs::create_dir_all(".opencode/")` with permissions set via `std::fs::set_permissions()`.
- **Temp file**: Use `tempfile::NamedTempFile` in the `.opencode/` directory for safe atomic write.

**Alternatives Considered**:
- SQLite: Rejected — heavyweight dependency for simple key-value state
- Memory-mapped file: Rejected — complex, no benefit for <100KB files
- Environment variables: Rejected — can't persist structured state across subprocess invocations
- Embed in .mv2 file: Rejected — couples session state to memory storage; different lifecycle

---

## R3: Fail-Open Pattern Implementation

**Decision**: `handle_with_failopen<F>` wrapper that catches both `Result::Err` and panics, returning a valid default `HookOutput` and emitting `tracing::warn!`.

**Rationale**: PRD M-5 requires that no plugin operation ever blocks the developer's workflow. The wrapper uses `std::panic::catch_unwind(AssertUnwindSafe(..))` to catch panics and standard `Result` matching for errors. This guarantees valid JSON output on stdout regardless of internal failures.

**Implementation Details**:
```rust
fn handle_with_failopen<F>(handler: F) -> HookOutput
where F: FnOnce() -> Result<HookOutput, RustyBrainError>
{
    match std::panic::catch_unwind(AssertUnwindSafe(|| handler())) {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "handler failed, fail-open");
            HookOutput::default()
        }
        Err(_panic) => {
            tracing::warn!("handler panicked, fail-open");
            HookOutput::default()
        }
    }
}
```

**Key Considerations**:
- `HookOutput::default()` serializes to `{}` (all fields `None`), which is a valid no-op response
- For `MindToolOutput`, fail-open returns `{ success: false, error: "internal error" }` — structured error, not silent
- WARN traces go to stderr only, never interfering with stdout JSON protocol
- `AssertUnwindSafe` is required because handler closures capture mutable references; this is safe because we don't continue using the state after a panic

**Alternatives Considered**:
- Let panics propagate (crash): Rejected — violates M-5; crashes block OpenCode
- Return exit code instead of JSON: Rejected — OpenCode expects structured output; non-zero exit without JSON is worse than fail-open JSON
- Log to file instead of stderr: Rejected — adds file I/O; stderr is the convention (matches 004-tool-output-compression)

---

## R4: Deduplication Hash Strategy

**Decision**: `std::collections::hash_map::DefaultHasher` with `tool_name + summary` as the hash key, stored as 16-byte hex string in the sidecar.

**Rationale**: The dedup cache prevents storing the same tool+summary observation twice within a session (M-4). `DefaultHasher` is fast, available in std (no new dependency), and sufficient for session-scoped collision avoidance. The hash does not need to be cryptographic — it's an optimization, not a security boundary.

**Implementation Details**:
```rust
fn compute_dedup_hash(tool_name: &str, summary: &str) -> String {
    use std::hash::{Hash, Hasher};
    use std::collections::hash_map::DefaultHasher;
    let mut hasher = DefaultHasher::new();
    tool_name.hash(&mut hasher);
    summary.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}
```

**LRU Eviction**:
- Vec-based: `dedup_hashes: Vec<String>` with max 1024 entries
- New entry appended to end (most recent)
- On capacity: `remove(0)` evicts oldest entry (front of Vec)
- Duplicate check: `contains()` is O(n) but acceptable at n=1024 (~16KB of hex strings)
- On duplicate hit, move existing entry to end (refresh LRU position)

**Alternatives Considered**:
- `lru` crate: Rejected — adds dependency for trivial data structure at n=1024 (Constitution XIII)
- SHA-256: Rejected — overkill; `DefaultHasher` provides sufficient collision resistance for 1024 entries
- Store full tool_name+summary: Rejected — increases sidecar size and sensitivity (SEC-4)
- No dedup: Rejected — violates M-4; would create redundant observations

---

## R5: Mind API Integration Patterns

**Decision**: Each handler creates its own `Mind` instance via `Mind::open(config)` or `Mind::open_read_only(config)`, using `MindConfig` resolved from environment and path resolution.

**Rationale**: Each subprocess invocation is independent — no shared state between invocations. The `get_mind()` singleton is designed for long-lived processes (like the hooks crate) and would require process-level lifecycle management that doesn't apply here.

**Usage by Handler**:

| Handler | Mind Access | Locking | APIs Used |
|---------|------------|---------|-----------|
| chat_hook | `Mind::open(config)` | `mind.with_lock()` | `get_context(query)` |
| tool_hook | `Mind::open(config)` | `mind.with_lock()` | `remember(obs_type, tool_name, summary, content, metadata)` |
| mind_tool (search) | `Mind::open_read_only(config)` | `mind.with_lock()` | `search(query, limit)` |
| mind_tool (ask) | `Mind::open_read_only(config)` | `mind.with_lock()` | `ask(question)` |
| mind_tool (recent) | `Mind::open_read_only(config)` | `mind.with_lock()` | `timeline(limit, true)` |
| mind_tool (stats) | `Mind::open_read_only(config)` | `mind.with_lock()` | `stats()` |
| mind_tool (remember) | `Mind::open(config)` | `mind.with_lock()` | `remember(obs_type, tool_name, summary, content, metadata)` |
| session_cleanup | `Mind::open(config)` | `mind.with_lock()` | `save_session_summary(decisions, files, summary)` |

**MindConfig Resolution**:
1. `MindConfig::from_env()` — reads env vars (`MEMVID_MIND_DEBUG`, etc.)
2. Override `memory_path` with result from `resolve_memory_path(cwd, "opencode", false)`
3. Result: config pointing to `.agent-brain/mind.mv2` in the project directory

---

## R6: Context Injection Format

**Decision**: Chat hook returns `HookOutput` with `system_message` containing formatted memory context (human-readable text) and `hook_specific_output` containing the structured `InjectedContext` JSON.

**Rationale**: The `HookOutput.system_message` field is designed for injecting text into the AI agent's system prompt. Formatted text is immediately useful to any agent. The `hook_specific_output` carries the raw structured data for agents that want to parse it programmatically.

**Format of `system_message`**:
```
# 🧠 Memory Context

## Recent Observations
- [Discovery] (2026-03-03 10:15) tool_name: summary text
- [Decision] (2026-03-03 09:30) tool_name: summary text

## Relevant Memories
- [Pattern] (2026-03-02 14:20) tool_name: summary text (score: 0.85)

## Session Summaries
- Session 2026-03-02: "Implemented authentication module" (12 observations)

📁 Project: **project-name**
💾 Memory: `.agent-brain/mind.mv2` (1234 KB)
```

**Alternatives Considered**:
- JSON-only in `system_message`: Rejected — less readable for the AI agent
- Structured data only in `hook_specific_output`: Rejected — many agents only read `system_message`
- Custom field on HookOutput: Rejected — AR says DO NOT MODIFY `crates/types`

---

## R7: Session ID Handling (RESOLVED 2026-03-11)

**Decision**: Use OpenCode's native session ID from `input.sessionID` / `event.session_id`. No UUID generation needed.

**Rationale**: Research confirmed OpenCode provides session IDs natively in all event payloads. The JS wrapper extracts `sessionID` from hook inputs and `session_id` from event objects. The session ID is passed to the Rust CLI as part of the serialized HookInput JSON.

**Sanitization**: The existing `sidecar::sidecar_path()` function sanitizes the session ID (replaces non-alphanumeric characters except `-` and `_` with `-`) to prevent path traversal.

**PRD Q2 Status**: RESOLVED — OpenCode passes session IDs natively.

---

## R8: Orphan Cleanup Strategy

**Decision**: On session start, scan `.opencode/` for `session-*.json` files with mtime > 24 hours and delete them. Fail-open on any error.

**Rationale**: Sessions that terminate abnormally (crash, kill) leave orphaned sidecar files. Scanning on session start is self-healing with zero operational overhead (no background process, no cron job). The 24-hour TTL ensures active sessions aren't accidentally cleaned up even during long-running work.

**Implementation Details**:
- Use `std::fs::read_dir(".opencode/")` to list files
- Filter by pattern: filename starts with `session-` and ends with `.json`
- Check `metadata.modified()` — if older than 24 hours, delete
- On any I/O error (read_dir, metadata, delete): `tracing::warn!` and continue scanning
- Do NOT recurse into subdirectories (SEC-12)

---

## R9: JS Wrapper Dedup Architecture (NEW 2026-03-11)

**Decision**: Deduplication moves from Rust sidecar file to in-memory `Map<string, Set<string>>` in the JS wrapper. Sidecar file retains only session metadata (observation count, timestamps).

**Rationale**: Since the OpenCode plugin is a long-lived in-process JS module (not subprocess-per-event), it can maintain session state in memory. This eliminates sidecar file I/O from the tool hook hot path:
- **Before**: Tool hook → read sidecar JSON → check hash → write sidecar JSON → shell out to Rust CLI
- **After**: Tool hook → check in-memory Set → if new: shell out to Rust CLI, increment counter

The sidecar file is still written for session metadata needed by session cleanup (observation count, created_at, last_updated), but not on every tool hook invocation.

**Implementation Details**:
```typescript
const dedupCache = new Map<string, Set<string>>()

function isDuplicate(sessionId: string, toolName: string, summary: string): boolean {
  const hashes = dedupCache.get(sessionId) ?? new Set()
  const hash = computeHash(toolName, summary)
  if (hashes.has(hash)) return true
  if (hashes.size >= 1024) {
    // FIFO eviction: Set iteration order is insertion order, so
    // values().next() returns the first-inserted (oldest) entry.
    // This is FIFO, not strict LRU (no promotion on re-access),
    // but acceptable at n=1024 for session-scoped dedup.
    const first = hashes.values().next().value
    hashes.delete(first)
  }
  hashes.add(hash)
  dedupCache.set(sessionId, hashes)
  return false
}
```

**Hash Algorithm**: Use a simple FNV-1a-style string hash of `toolName + "\0" + summary` → 16-char hex string. Exact hash match with Rust's `DefaultHasher` is NOT required since dedup is now purely in JS. Any hash with sufficient collision resistance at n=1024 is acceptable. Recommended implementation:

```typescript
function computeHash(toolName: string, summary: string): string {
  const input = `${toolName}\0${summary}`
  let hash = 0x811c9dc5 // FNV offset basis (32-bit)
  for (let i = 0; i < input.length; i++) {
    hash ^= input.charCodeAt(i)
    hash = (hash * 0x01000193) >>> 0 // FNV prime, unsigned 32-bit
  }
  return hash.toString(16).padStart(8, '0')
}
```

**Alternatives Considered**:
- Keep sidecar-based dedup (original design): Rejected — unnecessary I/O now that plugin is long-lived
- Eliminate sidecar entirely: Rejected — session metadata needed for cleanup summary
- Write sidecar on every tool hook: Rejected — adds latency to hot path without benefit

---

## R10: OpenCode Hook API Shapes (NEW 2026-03-11)

**Decision**: Document the hook input/output shapes observed during implementation for future reference.

**Rationale**: OpenCode's plugin hook API shapes are not fully documented in public docs. These shapes were inferred from working examples and OpenCode plugin source code during implementation.

**Hook API Shapes**:

- **`experimental.chat.system.transform`**: `async (input, output) => { ... }`
  - `input.sessionID` — OpenCode's native session identifier
  - `output.system` — string property for the system prompt (append memory context)
  - `output.context` — array property (alternative: push context strings)
  - Implementation appends `HookOutput.systemMessage` from Rust CLI to `output.system` or `output.context`

- **`tool.execute.after`**: `async (input, output) => { ... }`
  - `input.sessionID` — session identifier
  - `input.tool.name` — tool name string (canonical; `input.tool` is a string alias in some versions)
  - `input.tool.input` — tool arguments (canonical)
  - `input.result` — tool execution result (canonical; `input.output` is an alias in some versions)

- **`event`**: `async ({ event }) => { ... }`
  - `event.type` — event type string (e.g., `"session.created"`, `"session.deleted"`)
  - `event.session_id` — session identifier (canonical; `event.sessionID` is an alias in some versions)

- **`tool` (custom tool registration)**: `tool({ description, args, execute })`
  - `args` uses `tool.schema.string()`, `tool.schema.number()`, `tool.schema.enum([...])` with `.optional()`
  - `execute(args, context)` receives parsed args and `{ directory, worktree }` context
  - Return value is a string (displayed to user/agent)

**Shell Execution**: Implementation uses `node:child_process` `execFile` exclusively (not OpenCode's `$` Bun shell API) to prevent shell injection and simplify the code. The `$` API was considered but rejected as unnecessary complexity — `execFile` is safer and portable.
