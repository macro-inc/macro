---
pr: 8384
title: "fix(agents): show sdk operations in inline activity"
date: 2026-10-21
area: "agents"
crates:
  - "agent_code_mode"
  - "agent_fold"
  - "folds"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agent-activity/agent-activity.test.tsx"
  - "apps/web/src/features/agent-activity/agent-activity.tsx"
  - "apps/web/src/features/agent-activity/queries/code-activity.ts"
  - "apps/web/src/features/block-agent/state/code-execution.ts"
  - "apps/web/src/features/block-agent/views/CodeExecutionPart.tsx"
  - "apps/web/src/lib/queries/agent-session/code-execution.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/domain/models.rs"
  - "crates/agent_code_mode/src/domain/service.rs"
  - "crates/agent_code_mode/src/domain/service/test.rs"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/harness/macro_tools.rs"
  - "crates/folds/agent_fold/src/domain/model/segment.rs"
  - "crates/folds/agent_fold/src/domain/model/segment/code_execution.rs"
  - "crates/folds/agent_fold/src/domain/model/segment/test.rs"
  - "crates/folds/agent_fold/src/domain/test/macro_tools.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): show sdk operations in inline activity

[#8384](https://github.com/macro-inc/macro/pull/8384), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Inline agent conversations showed a generic code-execution step even when the SDK activity journal already identified the operations being performed.

## Fix

- Show observed SDK operations in live inline steps and retain their names and outcomes in saved conversation snapshots.
- Reuse the full session view’s execution query, preserving cached activity through refresh failures and rejecting mismatched execution records.
- Preserve internal code-tool JSON across agent harness classifications, including native JSON and MCP text results.
- Update the chat walkthrough and area guides for the shared behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-activity/agent-activity.test.tsx`

## Prior art

_not recorded_
