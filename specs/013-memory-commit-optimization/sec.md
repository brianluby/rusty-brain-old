# 013-sec-memory-commit-optimization

> **Document Type:** Security Review (Lightweight)
> **Audience:** LLM agents, human reviewers
> **Status:** Draft
> **Last Updated:** 2026-03-18 <!-- @auto -->
> **Reviewer:** bluby <!-- @human-required -->
> **Risk Level:** Low <!-- @human-required -->

---

## Review Tier Legend

| Marker | Tier | Speckit Behavior |
|--------|------|------------------|
| 🔴 `@human-required` | Human Generated | Prompt human to author; blocks until complete |
| 🟡 `@human-review` | LLM + Human Review | LLM drafts → prompt human to confirm/edit; blocks until confirmed |
| 🟢 `@llm-autonomous` | LLM Autonomous | LLM completes; no prompt; logged for audit |
| ⚪ `@auto` | Auto-generated | System fills (timestamps, links); no prompt |

---

## Severity Definitions

| Level | Label | Definition |
|-------|-------|------------|
| 🔴 | **Critical** | Immediate exploitation risk; data breach or system compromise likely |
| 🟠 | **High** | Significant risk; exploitation possible with moderate effort |
| 🟡 | **Medium** | Notable risk; exploitation requires specific conditions |
| 🟢 | **Low** | Minor risk; limited impact or unlikely exploitation |

---

## Linkage ⚪ `@auto`

| Document | ID | Relationship |
|----------|-----|--------------|
| Parent PRD | 013-prd-memory-commit-optimization.md | Feature being reviewed |
| Architecture Review | 013-ar-memory-commit-optimization.md | Technical implementation |

---

## Purpose

This is a **lightweight security review** intended to catch obvious security concerns early in the product lifecycle. It is NOT a comprehensive threat model. Full threat modeling should occur during implementation when infrastructure-as-code and concrete implementations exist.

**This review answers three questions:**
1. What does this feature expose to attackers?
2. What data does it touch, and how sensitive is that data?
3. What's the impact if something goes wrong?

**Scope of this review:**
- ✅ Attack surface identification
- ✅ Data classification
- ✅ High-level CIA assessment
- ❌ Detailed threat enumeration (deferred to implementation)
- ❌ Penetration testing (deferred to implementation)
- ❌ Compliance audit (separate process)

---

## Feature Security Summary

### One-line Summary 🔴 `@human-required`
> This feature changes the timing of internal `commit()` calls within a local CLI tool and adds a hardcoded tool name filter — no new attack surface, no network exposure, no change to data sensitivity.

### Risk Assessment 🔴 `@human-required`
> **Risk Level:** Low
> **Justification:** All changes are internal to a local CLI binary operating on local filesystem only. No new endpoints, no new data types, no network communication, no authentication boundaries. The feature modifies when `commit()` is called (batching vs. per-observation) and adds a constant-based filter on tool names.

---

## Attack Surface Analysis

### Exposure Points 🟡 `@human-review`

| Exposure Type | Details | Authentication | Authorization | Notes |
|---------------|---------|----------------|---------------|-------|
| **None** | **Feature has no external exposure** | — | — | Local CLI tool; all I/O is local filesystem via existing paths |

### Attack Surface Diagram 🟢 `@llm-autonomous`

```mermaid
flowchart LR
    subgraph "Local Machine Only"
        CC[Claude Code Hook] -->|"stdin JSON"| RB[rusty-brain CLI]
        RB -->|"put()/commit()"| MV2[".mv2 File (local)"]
        RB -->|"read/write"| DEDUP[".dedup-cache.json (local)"]
    end

    style CC fill:#9f9,stroke:#333
    style RB fill:#9f9,stroke:#333
    style MV2 fill:#9f9,stroke:#333
    style DEDUP fill:#9f9,stroke:#333
```

No trust boundaries are crossed. The CLI receives structured JSON on stdin from Claude Code hooks (same-machine, same-user process) and writes to local files owned by the same user.

### Exposure Checklist 🟢 `@llm-autonomous`

- [x] **Internet-facing endpoints require authentication** — N/A, no internet-facing endpoints
- [x] **No sensitive data in URL parameters** — N/A, no URLs
- [x] **File uploads validated** — N/A, no file uploads
- [x] **Rate limiting configured** — N/A, no public endpoints
- [x] **CORS policy is restrictive** — N/A, no web endpoints
- [x] **No debug/admin endpoints exposed** — N/A, no endpoints
- [x] **Webhooks validate signatures** — N/A, no webhooks

---

## Data Flow Analysis

### Data Inventory 🟡 `@human-review`

| Data Element | PRD Entity | Classification | Source | Destination | Retention | Encrypted Rest | Encrypted Transit | Residency |
|--------------|------------|----------------|--------|-------------|-----------|----------------|-------------------|-----------|
| Buffered observations | ObservationBuffer | Internal | Claude Code hook stdin | In-memory Vec (process memory) | Session lifetime (cleared on flush) | N/A (memory only) | N/A (local) | Local machine |
| Observation content | — (unchanged) | Internal | Claude Code hook stdin | `.mv2` file via memvid-core | Permanent (in `.mv2`) | Per memvid encoding | N/A (local) | Local machine |
| Dedup hashes | DedupCache | Internal | Computed from observations | `.dedup-cache.json` | Persistent | No | N/A (local) | Local machine |
| Buffer count/byte size | ObservationBuffer | Public | Computed internally | Process memory only | Session lifetime | N/A | N/A | Local machine |
| Tool name (for filtering) | — | Public | Claude Code hook stdin | Not stored (used for gate decision) | None | N/A | N/A | N/A |

### Data Classification Reference 🟢 `@llm-autonomous`

| Level | Label | Description | Examples | Handling Requirements |
|-------|-------|-------------|----------|----------------------|
| 1 | **Public** | No impact if disclosed | Marketing content, public docs | No special handling |
| 2 | **Internal** | Minor impact if disclosed | Internal configs, non-sensitive logs | Access controls, no public exposure |
| 3 | **Confidential** | Significant impact if disclosed | PII, user data, credentials | Encryption, audit logging, access controls |
| 4 | **Restricted** | Severe impact if disclosed | Payment data, health records, secrets | Encryption, strict access, compliance requirements |

### Data Flow Diagram 🟢 `@llm-autonomous`

```mermaid
flowchart TD
    subgraph Input
        HOOK["Claude Code Hook (stdin JSON)"]
    end

    subgraph "Filtering (hooks crate)"
        HOOK -->|"tool_name"| GATE{"is_tool_allowed()"}
        GATE -->|"Not allowed"| DROP[Discard]
        GATE -->|"Allowed"| DEDUP_CHK[Dedup Check]
        DEDUP_CHK -->|"Duplicate"| DROP
    end

    subgraph "Buffering (core crate, in-memory)"
        DEDUP_CHK -->|"Unique observation"| PUT["backend.put()"]
        PUT --> BUF["ObservationBuffer (count + bytes)"]
    end

    subgraph "Persistence (on flush)"
        BUF -->|"flush()"| COMMIT["backend.commit()"]
        COMMIT --> MV2[".mv2 File"]
    end

    subgraph "Metadata (local files)"
        DEDUP_CHK -.->|"hash"| CACHE[".dedup-cache.json"]
    end

    style DROP fill:#ccc,stroke:#333
    style BUF fill:#ff9,stroke:#333
    style MV2 fill:#9cf,stroke:#333
```

### Data Handling Checklist 🟢 `@llm-autonomous`

- [x] **No Restricted data stored unless absolutely required** — No restricted data involved
- [x] **Confidential data encrypted at rest** — No confidential data; observation content classification unchanged from baseline
- [x] **All data encrypted in transit (TLS 1.2+)** — N/A, no network transit
- [x] **PII has defined retention policy** — N/A, no PII collected by this feature
- [x] **Logs do not contain Confidential/Restricted data** — Project principle: no observation content at INFO or above
- [x] **Secrets are not hardcoded** — No secrets involved
- [x] **Data minimization applied** — Tool filtering reduces stored data by ~50%
- [x] **Data residency requirements documented** — Local filesystem only

---

## Third-Party & Supply Chain 🟡 `@human-review`

### New External Services

| Service | Purpose | Data Shared | Communication | Approved? |
|---------|---------|-------------|---------------|-----------|
| None | — | — | — | — |

No new external services introduced.

### New Libraries/Dependencies

| Library | Version | License | Purpose | Security Check |
|---------|---------|---------|---------|----------------|
| None | — | — | — | — |

No new dependencies introduced. All changes use existing workspace crates and the pinned memvid-core.

### Supply Chain Checklist

- [x] **All new services use encrypted communication** — N/A, no new services
- [x] **Service agreements/ToS reviewed** — N/A
- [x] **Dependencies have acceptable licenses** — N/A, no new dependencies
- [x] **Dependencies are actively maintained** — N/A
- [x] **No known critical vulnerabilities** — N/A

---

## CIA Impact Assessment

If this feature is compromised, what's the impact?

### Confidentiality 🟡 `@human-review`

> **What could be disclosed?**

| Asset at Risk | Classification | Exposure Scenario | Impact | Likelihood |
|---------------|----------------|-------------------|--------|------------|
| Buffered observations (in-memory) | Internal | Local process memory dump while observations are buffered but not yet flushed | Low | Very Low |
| Observation content (in `.mv2`) | Internal | Unchanged from baseline — file access requires local filesystem permissions | Low | Low |

**Confidentiality Risk Level:** Low

The buffer exists in process memory for the duration of a session (or until auto-flush). This is the same memory space where observations already transiently existed in the current put+commit flow. No new confidentiality exposure.

### Integrity 🟡 `@human-review`

> **What could be modified or corrupted?**

| Asset at Risk | Modification Scenario | Impact | Likelihood |
|---------------|----------------------|--------|------------|
| `.mv2` file | Crash during `commit()` corrupts file | Medium | Low |
| Buffered observations | Process memory corruption loses unflushed observations | Low | Very Low |
| Allowed tool set | Source code modification changes filtering behavior | Low | Very Low |

**Integrity Risk Level:** Low

The primary integrity concern is `.mv2` file corruption during `commit()`. This risk is unchanged from baseline — memvid-core's `commit()` behavior is identical whether called once or 50 times. The cross-process file lock (fs2) prevents concurrent write corruption. Loss of unflushed observations on crash is an explicitly accepted trade-off (PRD R-1).

### Availability 🟡 `@human-review`

> **What could be disrupted?**

| Service/Function | Disruption Scenario | Impact | Likelihood |
|------------------|---------------------|--------|------------|
| Memory storage | Buffer memory exhaustion in extremely long session | Low | Very Low |
| Flush operation | Lock contention with concurrent sessions delays flush | Low | Low |

**Availability Risk Level:** Low

The auto-flush threshold (500 obs / 10MB) bounds memory usage. Lock contention is unchanged from baseline — the same fs2 file lock is used, just acquired less frequently (per flush instead of per observation).

### CIA Summary 🟢 `@llm-autonomous`

| Dimension | Risk Level | Primary Concern | Mitigation Priority |
|-----------|------------|-----------------|---------------------|
| **Confidentiality** | Low | Buffered observations in process memory | Low — same transient exposure as baseline |
| **Integrity** | Low | `.mv2` corruption on crash during commit | Low — unchanged from baseline; file lock prevents concurrent corruption |
| **Availability** | Low | Buffer memory exhaustion | Low — auto-flush at 500 obs / 10MB |

**Overall CIA Risk:** Low — All changes are internal buffering and filtering within a local CLI tool. No new attack surface, no new data sensitivity, no change to the trust model.

---

## Trust Boundaries 🟡 `@human-review`

```mermaid
flowchart TD
    subgraph "Same Trust Level (local user process)"
        CC["Claude Code (parent process)"]
        HOOK["rusty-brain CLI (hook process)"]
        FS["Local Filesystem (.mv2, .dedup-cache.json)"]
    end

    CC -->|"stdin JSON (same user)"| HOOK
    HOOK -->|"local file I/O"| FS
```

No trust boundaries are crossed by this feature. All components run as the same local user:
- Claude Code invokes rusty-brain as a subprocess (same user, same machine)
- rusty-brain reads/writes files owned by the same user
- No network communication, no privilege escalation, no cross-user access

The tool name filter (`ALLOWED_TOOLS`) receives input from Claude Code's hook JSON, which is a trusted same-process source. Even if a malicious tool name were injected, the filter would simply allow or deny storage — no injection vector exists since tool names are compared against a hardcoded string slice, not used in queries or commands.

### Trust Boundary Checklist 🟢 `@llm-autonomous`

- [x] **All input from untrusted sources is validated** — N/A, input is from trusted same-user Claude Code process; tool name is compared against constant slice (no injection)
- [x] **External API responses are validated** — N/A, no external APIs
- [x] **Authorization checked at data access, not just entry point** — N/A, no authorization boundary
- [x] **Service-to-service calls are authenticated** — N/A, no service calls

---

## Known Risks & Mitigations 🟡 `@human-review`

| ID | Risk Description | Severity | Mitigation | Status | Owner |
|----|------------------|----------|------------|--------|-------|
| R1 | Crash before flush loses buffered observations | 🟢 Low | Auto-flush at 500 obs / 10MB limits max loss; existing `.mv2` remains uncorrupted | Accepted | bluby |
| R2 | Tool name allowlist bypass via crafted hook input | 🟢 Low | Hook input comes from trusted Claude Code process (same user); allowlist is a hardcoded constant, not a configurable surface | Mitigated | — |

### Risk Acceptance 🔴 `@human-required`

| Risk ID | Accepted By | Date | Justification | Review Date |
|---------|-------------|------|---------------|-------------|
| R1 | bluby | 2026-03-18 | Crash loss bounded by auto-flush threshold; explicitly accepted in PRD (R-1, W-3) | 2026-06-18 |

---

## Security Requirements 🟡 `@human-review`

Based on this review, the implementation MUST satisfy:

### Authentication & Authorization

| Req ID | Requirement | PRD AC | Verification Method |
|--------|-------------|--------|---------------------|
| — | N/A — no authentication or authorization boundaries | — | — |

### Data Protection

| Req ID | Requirement | PRD AC | Verification Method |
|--------|-------------|--------|---------------------|
| SEC-1 | Observation content MUST NOT be logged at INFO level or above | — | Code review + grep for tracing::info/warn/error containing observation content |
| SEC-2 | The observation buffer MUST be cleared after successful flush to prevent stale data retention in memory | AC-2 | Unit test verifying buffer is empty after flush |

### Input Validation

| Req ID | Requirement | PRD AC | Verification Method |
|--------|-------------|--------|---------------------|
| SEC-3 | Tool name filtering MUST use exact string comparison against a hardcoded constant (no regex, no pattern matching on user-controlled input) | AC-5, AC-6, AC-7 | Code review + unit test |

### Operational Security

| Req ID | Requirement | PRD AC | Verification Method |
|--------|-------------|--------|---------------------|
| SEC-4 | `flush()` MUST acquire cross-process file lock before calling `commit()` to prevent concurrent write corruption | AC-9 | Unit test verifying lock acquisition |
| SEC-5 | If `commit()` fails, the buffer MUST NOT be cleared (allow retry without data loss) | — | Unit test with mock backend that fails on commit |

---

## Compliance Considerations 🟡 `@human-review`

| Regulation | Applicable? | Relevant Requirements | N/A Justification |
|------------|-------------|----------------------|-------------------|
| GDPR | N/A | — | Local-only CLI tool; no personal data collection, no data controller/processor relationship |
| CCPA | N/A | — | No consumer personal information collected or sold |
| SOC 2 | N/A | — | Not a SaaS product; no hosted service or customer data |
| HIPAA | N/A | — | No protected health information |
| PCI-DSS | N/A | — | No payment card data |
| Other | N/A | — | No regulatory requirements applicable to a local developer CLI tool |

---

## Review Findings

### Issues Identified 🟡 `@human-review`

| ID | Finding | Severity | Category | Recommendation | Status |
|----|---------|----------|----------|----------------|--------|
| — | No security issues identified | — | — | — | — |

No findings. The feature introduces no new attack surface, no new data sensitivity, and no changes to trust boundaries.

### Positive Observations 🟢 `@llm-autonomous`

- Tool filtering reduces stored data volume by ~50%, improving data minimization posture
- Hardcoded allowlist (not configurable) eliminates configuration-based bypass risk
- Auto-flush threshold bounds both memory usage and crash-loss window
- No new dependencies eliminates supply chain risk
- Existing cross-process file lock reused for `flush()` — no new locking mechanism
- Architecture explicitly prohibits logging observation content at INFO+ level

---

## Open Questions 🟡 `@human-review`

No open security questions.

---

## Changelog ⚪ `@auto`

| Version | Date | Author | Changes |
|---------|------|--------|---------|
| 0.1 | 2026-03-18 | Claude | Initial review |

---

## Review Sign-off 🔴 `@human-required`

| Role | Name | Date | Decision |
|------|------|------|----------|
| Security Reviewer | bluby | 2026-03-18 | Approved |
| Feature Owner | bluby | 2026-03-18 | Acknowledged |

### Conditions for Approval (if applicable) 🔴 `@human-required`

No conditions — approved unconditionally.

---

## Security Requirements Traceability 🟢 `@llm-autonomous`

| SEC Req ID | PRD Req ID | PRD AC ID | Test Type | Test Location |
|------------|------------|-----------|-----------|---------------|
| SEC-1 | — | — | Code review | grep for observation content in tracing macros |
| SEC-2 | M-2 | AC-2 | Unit | crates/core/src/mind/buffer.rs tests |
| SEC-3 | M-5, M-6, M-7 | AC-5, AC-6, AC-7 | Unit | crates/hooks/src/tool_filter.rs tests |
| SEC-4 | M-9 | AC-9 | Unit | crates/core/src/mind/write.rs tests |
| SEC-5 | — | — | Unit | crates/core/src/mind/write.rs tests (mock backend) |

---

## Review Checklist 🟢 `@llm-autonomous`

Before marking as Approved:
- [x] Attack surface documented with auth/authz status for each exposure
- [x] Exposure Points table has no contradictory rows (only "None" row present)
- [x] All PRD Data Model entities appear in Data Inventory (ObservationBuffer, DedupCache, observation content)
- [x] All data elements are classified using the 4-tier model
- [x] Third-party dependencies and services are listed (none)
- [x] CIA impact is assessed with Low/Medium/High ratings (all Low)
- [x] Trust boundaries are identified (none crossed)
- [x] Security requirements have verification methods specified
- [x] Security requirements trace to PRD ACs where applicable
- [x] No Critical/High findings remain Open
- [x] Compliance N/A items have justification
- [x] Risk acceptance has named approver and review date
