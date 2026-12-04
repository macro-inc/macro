---
pr: 7574
title: "fix(agents): reduce latency before first streamed answer"
date: 2026-10-06
area: "agents"
crates:
  - "agent_harness_service"
  - "agent_session"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/configure-session-model.test.ts"
  - "apps/web/src/features/block-agent/context/configure-session-model.ts"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/first_output.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/service/test/first_output.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "services/agent_harness_service/src/config.rs"
severity: user-facing
source: backfilled
---

# fix(agents): reduce latency before first streamed answer

[#7574](https://github.com/macro-inc/macro/pull/7574), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

New AI chats could wait for the 1.5-second log publication timer both when confirming model/effort settings and when receiving the first answer. This removes those waits and corrects the default in-memory model identifier. In local browser measurements, the same explicit Sonnet 5.5 prompt improved from 4.80 seconds to 1.41–1.70 seconds from Enter to readable answer text.

- Flush runtime replies immediately, publishing any preceding buffered frames in order so configuration confirmations unblock the first prompt.
- Use a 50 ms publication window for the first visible output and the initial 64 non-whitespace text characters of each live turn. Markdown prefixes cannot strand the first words behind the normal timer; later chunks and history replay retain the existing 1.5-second batching. Durable writes and fencing still precede publication.
- Reuse the frontend model/effort configuration helper so settings already confirmed by the runtime do not generate redundant control requests. Required confirmations and effort validation remain enforced.
- Qualify the default model as `anthropic/claude-sonnet-5-5`; the unqualified ID fell back to Opus even though the UI displayed Sonnet.
- Add regression coverage and update the AI browser verification guide.

Browser validation used the local stack and the `c → a → type → Enter` flow:

| Measurement | Enter to readable words |
| --- | ---: |
| Explicit Sonnet 5.5, before | 4,796 ms |
| Same model and prompt, after (three runs) | 1,695 / 1,412 / 1,410 ms |
| Default model, after | 1,713 ms |
| Follow-up message, after | 887 ms |

These are successful local samples, not a production benchmark; provider/cache latency varies. Attempts interrupted by unrelated shared Docker network changes were excluded. Verified actual default-model routing in traces, completion of the full answer, a follow-up, and transcript persistence after reload.

Validation passed:

- `cargo test -p agent_session --lib domain::service::test` — 57 tests
- `cargo test -p agent_harness_service --bin agent_harness_service` — 33 tests
- Frontend Vitest: `configure-session-model.test.ts` and `resolve-session-id.test.ts` — 23 tests
- `nix develop --command just check` and `git diff --check`
- All five QC reviews

Rust tests ran from the repository root with `SQLX_OFFLINE` unset. Hexagonal boundaries were checked: publication policy stays in the session domain, and authorization boundaries are preserved.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/context/configure-session-model.test.ts`
- `apps/web/src/features/block-agent/context/resolve-session-id.test.ts`

## Prior art

_not recorded_
