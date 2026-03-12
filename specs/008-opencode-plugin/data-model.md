# Data Model: OpenCode Plugin Adapter

**Feature**: 008-opencode-plugin | **Date**: 2026-03-03 | **Updated**: 2026-03-11

---

## Entities

### MindToolInput

The structured input for the native mind tool, received as JSON on stdin.

| Field | Type | Required | Description | Validation |
|-------|------|----------|-------------|------------|
| mode | String | Yes | Operation mode: `search`, `ask`, `recent`, `stats`, `remember` | Validated against fixed whitelist (SEC-8) |
| query | Option\<String\> | Conditional | Search query or question text | Required for `search` and `ask` modes; ignored for others |
| content | Option\<String\> | Conditional | Content to store as observation | Required for `remember` mode; ignored for others |
| limit | Option\<usize\> | No | Maximum number of results to return | Applies to `search` and `recent` modes; defaults to 10 |

**Serde**: No `deny_unknown_fields` — unknown fields are silently ignored for forward compatibility (M-7, SEC-7).

**State Transitions**: N/A — stateless request/response.

---

### MindToolOutput

The structured output from the native mind tool, written as JSON to stdout.

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| success | bool | Yes | Whether the operation completed successfully |
| data | Option\<serde_json::Value\> | No | Mode-specific result data (see mode schemas below) |
| error_code | Option\<String\> | No | Stable machine-parseable error code (e.g. `"E_INPUT_INVALID_FORMAT"`). Present when success=false. Callers should branch on this field rather than parsing `error`. |
| error | Option\<String\> | No | Human-readable error message (present when success=false) |

**Mode-Specific `data` Schemas**:

- **search**: `Vec<SearchResult>` where SearchResult = `{ obs_type, summary, content_excerpt, timestamp, score, tool_name }`
- **ask**: `{ answer: Option<String> }` — synthesized answer or null if no relevant memories
- **recent**: `Vec<TimelineEntry>` where TimelineEntry = `{ obs_type, summary, timestamp, tool_name }`
- **stats**: `{ total_observations, total_sessions, date_range, file_size_bytes, type_breakdown }`
- **remember**: `{ observation_id: String }` — ULID of the stored observation

---

### SidecarState

Session-scoped state persisted as a JSON sidecar file (`.opencode/session-<id>.json`).

| Field | Type | Required | Description | Validation |
|-------|------|----------|-------------|------------|
| session_id | String | Yes | Unique session identifier (from HookInput or generated) | Non-empty after sanitization |
| created_at | DateTime\<Utc\> | Yes | When the session started | ISO 8601 format |
| last_updated | DateTime\<Utc\> | Yes | Last modification timestamp | ISO 8601 format; updated on every write |
| observation_count | u32 | Yes | Number of observations stored in this session | Incremented on each new (non-duplicate) observation |
| dedup_hashes | Vec\<String\> | Yes | Legacy field — retained for backward compatibility but no longer the primary dedup mechanism (dedup is now in-memory in JS wrapper per R9). May be empty in new sessions. | Each entry is a 16-char hex string from Rust DefaultHasher. Note: JS wrapper uses FNV-1a (8-char hex) — hash algorithms are intentionally independent since dedup is purely in JS. |

**Lifecycle**:
- Created on first tool hook invocation in a session (by Rust CLI)
- Updated with session metadata (observation_count, last_updated) on each new observation
- Dedup hashes field retained for backward compat but primary dedup is in JS wrapper (R9)
- Deleted on session cleanup (S-1)
- Orphaned files cleaned up after 24 hours (S-2)

**File Permissions**: 0600 (SEC-2)

**Corruption Recovery**: If deserialization fails, delete corrupt file and create fresh state with WARN trace.

---

### Plugin Wrapper (JS/TS Module)

TypeScript module for OpenCode plugin discovery (M-8, FR-012). Replaces the originally assumed static manifest file.

| Field | Type | Scope | Description |
|-------|------|-------|-------------|
| dedupCache | `Map<string, Set<string>>` | In-memory | Session-keyed dedup hash sets (max 1024 entries per session) |
| sessionMeta | `Map<string, SessionMeta>` | In-memory | Session metadata (observation count, timestamps) for cleanup |
| binaryPath | string | Config | Resolved path to `rusty-brain` CLI binary |

**SessionMeta** (in-memory, per session):

| Field | Type | Description |
|-------|------|-------------|
| sessionId | string | From OpenCode's `input.sessionID` |
| createdAt | Date | Session start time |
| observationCount | number | Incremented on each non-duplicate tool hook |

**Discovery**: Plugin file placed in `.opencode/plugins/rusty-brain.ts` (project-level) or `~/.config/opencode/plugins/` (global), or distributed via npm.

**Lifecycle**: Created when OpenCode loads plugins (startup); state cleared per-session via `session.created`/`session.deleted` events.

---

## Entity Relationships

```mermaid
erDiagram
    HOOK_INPUT ||--|| HOOK_OUTPUT : "produces"
    HOOK_INPUT ||--o| SIDECAR_STATE : "reads/updates metadata (tool hook)"
    MIND_TOOL_INPUT ||--|| MIND_TOOL_OUTPUT : "produces"
    PLUGIN_WRAPPER ||--o{ DEDUP_HASH : "holds in-memory (max 1024 per session)"
    PLUGIN_WRAPPER ||--o| SIDECAR_STATE : "writes metadata for cleanup"

    HOOK_INPUT {
        string session_id PK
        string cwd
        string hook_event_name
        string tool_name "optional"
        json tool_input "optional"
        json tool_response "optional"
    }

    HOOK_OUTPUT {
        bool continue_execution "Option~bool~ - serde rename: continue"
        string stop_reason "Option - serde rename: stopReason"
        bool suppress_output "Option~bool~ - serde rename: suppressOutput"
        string system_message "Option - serde rename: systemMessage (context injection)"
        string decision "Option - PreToolUse permission"
        string reason "Option - human-readable reason"
        json hook_specific_output "Option - serde rename: hookSpecificOutput (structured InjectedContext)"
    }

    SIDECAR_STATE {
        string session_id PK
        datetime created_at
        datetime last_updated
        u32 observation_count
        list dedup_hashes "Legacy - primary dedup in JS wrapper R9"
    }

    MIND_TOOL_INPUT {
        string mode "search|ask|recent|stats|remember"
        string query "optional"
        string content "optional"
        usize limit "optional"
    }

    MIND_TOOL_OUTPUT {
        bool success
        json data "optional, mode-specific"
        string error_code "optional, stable machine-parseable code"
        string error "optional, human-readable"
    }

    PLUGIN_WRAPPER {
        string binaryPath "Resolved path to rusty-brain CLI"
        map dedupCache "Map sessionId to Set of hashes - in-memory"
        map sessionMeta "Map sessionId to SessionMeta - in-memory"
    }

    DEDUP_HASH {
        string hash "16-char hex, held in-memory by JS wrapper"
    }
```

## Existing Types Used (from crates/types, DO NOT MODIFY)

| Type | Source | Usage |
|------|--------|-------|
| `HookInput` | `crates/types/src/hooks.rs` | Input for chat hook and tool hook handlers |
| `HookOutput` | `crates/types/src/hooks.rs` | Output from chat hook, tool hook, session cleanup handlers |
| `InjectedContext` | `crates/types/src/context.rs` | Returned by `Mind::get_context()`; serialized into `system_message` |
| `ObservationType` | `crates/types/src/observation.rs` | Used for `remember` operations (default: `Discovery`) |
| `Observation` | `crates/types/src/observation.rs` | Elements within `InjectedContext.recent_observations` and `relevant_memories` |
| `SessionSummary` | `crates/types/src/session.rs` | Elements within `InjectedContext.session_summaries` |
| `MindConfig` | `crates/types/src/config.rs` | Configuration for `Mind::open()` |
| `MindStats` | `crates/types/src/stats.rs` | Returned by `Mind::stats()` |
| `RustyBrainError` | `crates/types/src/error.rs` | Error type for all handler operations |

## Existing Types Used (from crates/core, DO NOT MODIFY)

| Type | Source | Usage |
|------|--------|-------|
| `Mind` | `crates/core/src/mind.rs` | Primary API for memory operations |
| `MemorySearchResult` | `crates/core/src/mind.rs` | Returned by `Mind::search()` |
| `TimelineEntry` | `crates/core/src/mind.rs` | Returned by `Mind::timeline()` |
