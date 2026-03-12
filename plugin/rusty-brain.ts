/**
 * rusty-brain OpenCode Plugin
 *
 * Thin TypeScript wrapper that bridges OpenCode's in-process plugin system
 * to the `rusty-brain` CLI binary via shell-out. All memory logic lives in
 * Rust — this wrapper handles event routing, in-memory dedup, and session
 * metadata tracking.
 */

import { type Plugin, tool } from "@opencode-ai/plugin"
import { execFile } from "node:child_process"
import { existsSync } from "node:fs"
import { homedir } from "node:os"
import { join } from "node:path"

// ---------------------------------------------------------------------------
// T029: Binary path resolution
// ---------------------------------------------------------------------------

/** Resolve the path to the `rusty-brain` binary. Returns null if not found. */
function resolveBinaryPath(): string | null {
  // Check common install locations
  const candidates = [
    join(homedir(), ".cargo", "bin", "rusty-brain"),
  ]

  for (const candidate of candidates) {
    if (existsSync(candidate)) {
      return candidate
    }
  }

  // Not found in known locations; caller decides whether to try PATH
  return null
}

const resolvedPath = resolveBinaryPath()
if (!resolvedPath) {
  console.warn("[rusty-brain] binary not found at known locations — falling back to PATH lookup")
}
/** Binary path used for shell-out: resolved absolute path or PATH fallback. */
const binaryPath = resolvedPath ?? "rusty-brain"

// ---------------------------------------------------------------------------
// T030: Shell-out helper
// ---------------------------------------------------------------------------

/**
 * Shell out to `rusty-brain opencode <subcommand>` with JSON on stdin.
 *
 * Uses `child_process.execFile` (never `exec`) to prevent shell injection.
 * Fail-open: returns null on any error.
 */
async function shellOut(
  subcommand: string,
  stdinData: string,
  cwd: string,
): Promise<unknown> {
  try {
    return await new Promise<unknown>((resolve) => {
      const child = execFile(
        binaryPath,
        ["opencode", subcommand],
        { cwd, timeout: 10_000, maxBuffer: 1024 * 1024 },
        (error, stdout) => {
          if (error) {
            console.warn(`[rusty-brain] ${subcommand} failed:`, error.message)
            resolve(null)
            return
          }
          try {
            resolve(stdout.trim() ? JSON.parse(stdout.trim()) : null)
          } catch {
            console.warn(`[rusty-brain] ${subcommand} returned invalid JSON`)
            resolve(null)
          }
        },
      )
      // Write JSON to stdin and close
      child.stdin?.write(stdinData)
      child.stdin?.end()
    })
  } catch (err) {
    console.warn(`[rusty-brain] ${subcommand} error:`, err)
    return null
  }
}

// ---------------------------------------------------------------------------
// T031: In-memory dedup data structures
// ---------------------------------------------------------------------------

/** Session-keyed dedup hash sets (max 1024 entries per session). */
const dedupCache = new Map<string, Set<string>>()

/** Per-session metadata for cleanup. */
interface SessionMeta {
  observationCount: number
  createdAt: Date
}
const sessionMeta = new Map<string, SessionMeta>()

/** FNV-1a 32-bit hash of toolName + summary. */
function computeHash(toolName: string, summary: string): string {
  const input = `${toolName}\0${summary}`
  let hash = 0x811c9dc5 // FNV offset basis (32-bit)
  for (let i = 0; i < input.length; i++) {
    hash ^= input.charCodeAt(i)
    hash = (hash * 0x01000193) >>> 0 // FNV prime, unsigned 32-bit
  }
  return hash.toString(16).padStart(8, "0")
}

/** Check if this tool+summary was already seen in this session. FIFO at 1024. */
function isDuplicate(
  sessionId: string,
  toolName: string,
  summary: string,
): boolean {
  const hash = computeHash(toolName, summary)
  let hashes = dedupCache.get(sessionId)
  if (!hashes) {
    hashes = new Set<string>()
    dedupCache.set(sessionId, hashes)
  }
  if (hashes.has(hash)) return true
  // FIFO eviction at 1024 entries
  if (hashes.size >= 1024) {
    const oldest = hashes.values().next().value
    if (oldest !== undefined) hashes.delete(oldest)
  }
  hashes.add(hash)
  return false
}

// ---------------------------------------------------------------------------
// Helper: summarize tool response for dedup and observation
// ---------------------------------------------------------------------------

function summarizeToolResponse(toolResponse: unknown): string {
  if (toolResponse === null || toolResponse === undefined) return ""
  if (typeof toolResponse === "string") return toolResponse.slice(0, 500)
  try {
    const json = JSON.stringify(toolResponse)
    return json.slice(0, 500)
  } catch {
    return ""
  }
}

// ---------------------------------------------------------------------------
// T032 + T033-T037: Plugin definition with all hooks
// ---------------------------------------------------------------------------

const plugin: Plugin = async (ctx) => {
  const { directory, worktree } = ctx
  const cwd = worktree || directory || process.cwd()

  return {
    // -----------------------------------------------------------------------
    // T033 [US1]: Chat Hook — Context Injection
    // -----------------------------------------------------------------------
    "experimental.chat.system.transform": async (input: any, output: any) => {
      try {
        const sessionId = input?.sessionID ?? "unknown"
        const hookInput = {
          session_id: sessionId,
          cwd,
          hook_event_name: "chat",
          transcript_path: "",
          permission_mode: "default",
        }

        const result = await shellOut(
          "chat-hook",
          JSON.stringify(hookInput),
          cwd,
        )

        if (result && typeof result === "object") {
          const hookOutput = result as Record<string, unknown>
          if (hookOutput.systemMessage && typeof hookOutput.systemMessage === "string") {
            // Append memory context to system prompt
            if (output && typeof output.system === "string") {
              output.system = output.system + "\n\n" + hookOutput.systemMessage
            } else if (output && Array.isArray(output.context)) {
              output.context.push(hookOutput.systemMessage)
            }
          }
        }
      } catch (err) {
        console.warn("[rusty-brain] chat hook error:", err)
        // Fail-open: return unmodified prompt
      }
    },

    // -----------------------------------------------------------------------
    // T034 [US2]: Tool Hook — Observation Capture with In-Memory Dedup
    // -----------------------------------------------------------------------
    "tool.execute.after": async (input: any, _output: any) => {
      try {
        const sessionId = input?.sessionID ?? "unknown"
        const toolName = input?.tool?.name ?? input?.tool ?? "unknown"
        const toolInput = input?.args ?? input?.tool?.input ?? {}
        const toolResponse = input?.output ?? input?.result ?? {}
        const summary = summarizeToolResponse(toolResponse)

        // In-memory dedup check — skip CLI call for duplicates (R9)
        if (isDuplicate(sessionId, toolName, summary)) return

        const hookInput = {
          session_id: sessionId,
          cwd,
          hook_event_name: "PostToolUse",
          transcript_path: "",
          permission_mode: "default",
          tool_name: toolName,
          tool_input: toolInput,
          tool_response: toolResponse,
        }

        await shellOut("tool-hook", JSON.stringify(hookInput), cwd)

        // Track observation count for session cleanup
        const meta = sessionMeta.get(sessionId) ?? {
          observationCount: 0,
          createdAt: new Date(),
        }
        meta.observationCount++
        sessionMeta.set(sessionId, meta)
      } catch (err) {
        console.warn("[rusty-brain] tool hook error:", err)
        // Fail-open: never throw
      }
    },

    // -----------------------------------------------------------------------
    // T036 [US4] + T037 [US6]: Event Hooks — Session Lifecycle
    // -----------------------------------------------------------------------
    event: async ({ event }: { event: { type: string; [key: string]: unknown } }) => {
      try {
        if (event.type === "session.created") {
          // T037 [US6]: Orphaned sidecar cleanup on session start
          const sessionId = String(event.session_id ?? event.sessionID ?? "unknown")
          const hookInput = {
            session_id: sessionId,
            cwd,
            hook_event_name: "SessionStart",
            transcript_path: "",
            permission_mode: "default",
          }
          await shellOut("session-start", JSON.stringify(hookInput), cwd)

          // Initialize session metadata
          sessionMeta.set(sessionId, {
            observationCount: 0,
            createdAt: new Date(),
          })
        } else if (event.type === "session.deleted") {
          // T036 [US4]: Session cleanup — generate summary
          const sessionId = String(event.session_id ?? event.sessionID ?? "unknown")
          const meta = sessionMeta.get(sessionId)
          const hookInput = {
            session_id: sessionId,
            cwd,
            hook_event_name: "Stop",
            transcript_path: "",
            permission_mode: "default",
            last_assistant_message: meta
              ? `Session had ${meta.observationCount} observations`
              : undefined,
          }
          await shellOut("session-cleanup", JSON.stringify(hookInput), cwd)

          // Clean up in-memory state for this session
          dedupCache.delete(sessionId)
          sessionMeta.delete(sessionId)
        }
      } catch (err) {
        console.warn("[rusty-brain] event hook error:", err)
        // Fail-open: never throw
      }
    },

    // -----------------------------------------------------------------------
    // T035 [US3]: Native Mind Tool
    // -----------------------------------------------------------------------
    tool: {
      mind: tool({
        description:
          "Search, query, and manage persistent project memory. Modes: search (find memories by keyword), ask (natural language question), recent (timeline), stats (storage info), remember (store new observation).",
        args: {
          mode: tool.schema.enum([
            "search",
            "ask",
            "recent",
            "stats",
            "remember",
          ]),
          query: tool.schema.string().optional(),
          content: tool.schema.string().optional(),
          limit: tool.schema.number().optional(),
        },
        async execute(
          args: {
            mode: string
            query?: string
            content?: string
            limit?: number
          },
          context: { directory: string; worktree: string },
        ) {
          try {
            const toolCwd = context.worktree || context.directory || cwd
            const mindInput = {
              mode: args.mode,
              query: args.query,
              content: args.content,
              limit: args.limit,
            }
            const result = await shellOut(
              "mind",
              JSON.stringify(mindInput),
              toolCwd,
            )
            if (result && typeof result === "object") {
              return JSON.stringify(result)
            }
            return JSON.stringify({ success: false, error: "internal error" })
          } catch (err) {
            console.warn("[rusty-brain] mind tool error:", err)
            return JSON.stringify({ success: false, error: "internal error" })
          }
        },
      }),
    },
  }
}

export default plugin
