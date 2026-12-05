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
source: enriched
---

# fix(agents): show sdk operations in inline activity

[#8384](https://github.com/macro-inc/macro/pull/8384), merged 2026-10-21.

## Symptom

Inline agent conversations showed a generic code execution row even when the execution journal contained SDK operation names.

## Root cause

Inline activity did not reuse the full session's code execution query, and harness classification could lose the internal tool result JSON.

## Fix

Build inline execution rows from the shared query and preserve operation names and outcomes in snapshots. Retain code-tool JSON across the harness tool result classifications.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
