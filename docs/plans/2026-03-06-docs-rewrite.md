# Docs Rewrite Implementation Plan

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Rewrite README.md for end users and extract developer content into docs/developer.md.

**Architecture:** README becomes a user-facing install + usage guide covering all five supported agents. All Rust build/crate/MSRV details move to docs/developer.md. No code changes — docs only.

**Tech Stack:** Markdown only.

---

### Task 1: Create docs/developer.md

**Files:**
- Create: `docs/developer.md`

**Step 1: Create the file with all developer content extracted from current README**

Content to include (in order):
1. H1: "Developer Guide"
2. Brief intro: "This guide covers building, testing, and extending rusty-brain..."
3. ## Build & Test — copy the four `cargo` commands block from README
4. ## Quality Gates — copy the numbered list from README
5. ## Crate Layout — copy the table from README
6. ## MSRV Policy — copy the Edition/MSRV bullets from README
7. ## Memory Path Policy — copy the entire section (canonical resolution, env vars, CLI override, migration notes) from README
8. ## Adding a New Dependency — copy the numbered steps from README
9. ## Adding a New Crate — copy the numbered steps + toml snippet from README
10. ## Spec-Driven Development — brief note: "All features follow a mandatory spec pipeline. See `specs/` and `CLAUDE.md` for the full workflow."

**Step 2: Verify file was created**

Run: `ls docs/developer.md && wc -l docs/developer.md`
Expected: file exists, ~80+ lines

**Step 3: Commit**

```bash
git add docs/developer.md
git commit -m "docs: add developer guide extracted from README"
```

---

### Task 2: Rewrite README.md

**Files:**
- Modify: `README.md` (full rewrite)

**Step 1: Write the new README**

Structure and content:

```markdown
# rusty-brain

Persistent memory for AI coding agents. Works across Claude Code, OpenCode, GitHub Copilot CLI, OpenAI Codex CLI, and Google Gemini CLI — all sharing a single memory store.

## How It Works

rusty-brain captures observations from your agent sessions and stores them in a local `.rusty-brain/mind.mv2` file at your project root. Any configured agent can read and write to the same memory store, so context flows across tools and sessions.

## Install the Binary

### macOS / Linux

```bash
curl -sSf https://raw.githubusercontent.com/brianluby/rusty-brain/main/install.sh | sh
```

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/brianluby/rusty-brain/main/install.ps1 | iex
```

## Agent Setup

After installing the binary, configure rusty-brain for each agent you use.

### Claude Code

```
/plugin marketplace add brianluby/rusty-brain
/plugin install rusty-brain@rusty-brain
```

### OpenCode

```bash
rusty-brain install --project --agents opencode
```

### GitHub Copilot CLI

```bash
rusty-brain install --project --agents copilot
```

### OpenAI Codex CLI

```bash
rusty-brain install --project --agents codex
```

### Google Gemini CLI

```bash
rusty-brain install --project --agents gemini
```

### All detected agents at once

```bash
rusty-brain install --project
```

Auto-detects which agents are installed and configures all of them. Use `--global` instead of `--project` to install system-wide (config placed in user-level directories).

## Using rusty-brain

Query your memory store directly from the terminal:

```bash
# Search memories
rusty-brain find "authentication"
rusty-brain find "error" --limit 5 --type decision

# Ask a question
rusty-brain ask "What database changes were made?"

# View recent activity
rusty-brain timeline
rusty-brain timeline --limit 20 --oldest-first

# View statistics
rusty-brain stats
```

All commands accept `--json` for structured output suitable for scripting or agent consumption.

## Memory Location

Memories are stored at `.rusty-brain/mind.mv2` in your project root. Add this to your `.gitignore` — memory files are project-local and not meant to be shared via source control.

```bash
echo '.rusty-brain/' >> .gitignore
```

**Migrating from an older version?** If you have an existing `.agent-brain/mind.mv2` or `.claude/mind.mv2`, rusty-brain will detect it on startup and show you the exact command to migrate.

## Contributing

See [docs/developer.md](docs/developer.md) for build instructions, crate layout, quality gates, and the spec-driven development workflow.

## License

Apache-2.0
```

**Step 2: Verify the file looks correct**

Run: `wc -l README.md`
Expected: ~80-90 lines (significantly shorter than the old README)

**Step 3: Commit**

```bash
git add README.md
git commit -m "docs: rewrite README for end users, move developer content to docs/developer.md"
```
