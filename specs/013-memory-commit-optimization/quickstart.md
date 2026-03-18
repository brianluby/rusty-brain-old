# Quickstart: Memory Commit Optimization

**Branch**: `013-memory-commit-optimization`

## What Changed

1. `Mind::remember()` now buffers observations (calls `put()` without `commit()`)
2. New `Mind::flush()` commits all buffered observations in one `commit()` call
3. Auto-flush at 500 observations or 10MB buffer size
4. Post-tool-use hook filters out discovery tools (`Read`, `Grep`, `Glob`, `WebFetch`, `WebSearch`, `NotebookRead`)
5. Stop hook calls `flush()` before `save_session_summary()`

## Build & Test

```bash
cargo build                       # Build
cargo test                        # All tests
cargo clippy -- -D warnings       # Lint
cargo fmt --check                 # Format check
```

## Key Files

| File | Change |
|------|--------|
| `crates/core/src/mind/buffer.rs` | NEW — `ObservationBuffer` struct |
| `crates/core/src/mind/mod.rs` | MODIFY — add `buffer` field to `Mind` |
| `crates/core/src/mind/write.rs` | MODIFY — `remember()`, `flush()`, `save_session_summary()` |
| `crates/hooks/src/tool_filter.rs` | NEW — `ALLOWED_TOOLS` constant, `is_tool_allowed()` |
| `crates/hooks/src/post_tool_use.rs` | MODIFY — add `is_tool_allowed()` gate |
| `crates/hooks/src/stop.rs` | MODIFY — call `flush()` before `save_session_summary()` |

## Implementation Order

1. `ObservationBuffer` + unit tests
2. `Mind::remember()` modification + unit tests
3. `Mind::flush()` + unit tests
4. `Mind::save_session_summary()` modification + tests
5. `ToolFilter` + unit tests
6. Post-tool-use hook modification + integration tests
7. Stop hook modification + integration tests
8. E2E file size validation test

## Verification

```bash
# All tests pass
cargo test

# No clippy warnings
cargo clippy -- -D warnings

# Formatted
cargo fmt --check
```
