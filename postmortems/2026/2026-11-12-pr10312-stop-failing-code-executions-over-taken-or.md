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
source: backfilled
---

# fix(agents): stop failing code executions over taken or missing IDs

[#10312](https://github.com/macro-inc/macro/pull/10312), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

ExecuteCode ("Workspace activity" in sessions) has been failing repeatedly. Models often pick example UUIDs (e.g. `123e4567-e89b-12d3-a456-426614174000`) for `execution_id`, and execution IDs are globally unique, so once any session used one, every later call with it failed with "execution ID unavailable" (~490 failures in the last week). Separately, records containing NUL characters failed to save because PostgreSQL JSONB rejects `\^@` (~74 failures). The caller-chosen ID only buys safe retries after a lost reply, so it shouldn't be required.

## Fix

- `execution_id` is optional: when omitted the server mints one and the receipt reports it. The tool description tells agents to omit it unless a repeated write would be harmful.
- When a requested ID isn't an exact retry (same source, actor and turn in this session), run under a fresh server-minted ID instead of failing. Retries still never adopt another account's or turn's result.
- The web card and activity view load the record by the receipt's ID, falling back to the requested one.
- Strip NUL characters from execution records before writing JSONB.
- Update the agent guide.

MACRO-5187

Macro agent session: https://macro.com/app/agent/1c192184-3cff-53fe-8592-0e09abebbd19

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`

## Prior art

_not recorded_
