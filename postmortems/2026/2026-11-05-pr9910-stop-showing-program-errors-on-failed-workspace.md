---
pr: 9910
title: "fix(agents): stop showing program errors on failed workspace activity"
date: 2026-11-05
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.tsx"
severity: user-facing
source: enriched
---

# fix(agents): stop showing program errors on failed workspace activity

[#9910](https://github.com/macro-inc/macro/pull/9910), merged 2026-11-05.

## Symptom

Failed Workspace activity rows in agent chat expanded to expose raw program errors.

## Root cause

`CodeExecutionToolCall` attached the error text as disclosure content for ended executions.

## Fix

Remove the expandable error body in `CodeExecutionToolCall.tsx`. Keep the ended state and status label on the row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
