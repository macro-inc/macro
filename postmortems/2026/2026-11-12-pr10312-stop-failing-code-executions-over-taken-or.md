---
pr: 10312
title: "fix(agents): stop failing code executions over taken or missing IDs"
date: 2026-11-12
area: "agents"
crates:
  - "agent_code_mode"
  - "web"
paths:
  - "apps/web/src/features/agent-activity/queries/code-activity.ts"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/state/code-execution.ts"
  - "apps/web/src/features/block-agent/views/code-execution-record.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/domain/service.rs"
  - "crates/agent_code_mode/src/domain/service/test.rs"
  - "crates/agent_code_mode/src/inbound/toolset.rs"
  - "crates/agent_code_mode/src/inbound/toolset/test.rs"
  - "crates/agent_code_mode/src/outbound/postgres.rs"
  - "crates/agent_code_mode/src/outbound/postgres/test.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): stop failing code executions over taken or missing IDs

[#10312](https://github.com/macro-inc/macro/pull/10312), merged 2026-11-12.

## Symptom

ExecuteCode rejected reused IDs and could fail to save records containing NUL characters.

## Root cause

Execution IDs were globally unique and caller-supplied, and PostgreSQL JSONB rejected NUL-containing record fields.

## Fix

Make the requested ID optional. Preserve exact retries and mint a fresh ID for other collisions, using the receipt ID in the UI. Remove NUL characters before storing JSONB in `agent_code_mode/src/outbound/postgres.rs`.

## How it was found

The PR body reports repeated unavailable-ID errors and JSONB write failures.

## Prevention

`agent_code_mode/src/domain/service/test.rs`, `inbound/toolset/test.rs`, and `outbound/postgres/test.rs` cover ID handling and persistence. `ToolCallPart.test.tsx` covers receipt-based lookup.

## Prior art

None found.
