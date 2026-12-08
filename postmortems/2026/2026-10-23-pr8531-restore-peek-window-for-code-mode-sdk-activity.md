---
pr: 8531
title: "fix(agents): restore peek window for code-mode SDK activity"
date: 2026-10-23
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): restore peek window for code-mode SDK activity

[#8531](https://github.com/macro-inc/macro/pull/8531), merged 2026-10-23.

## Symptom

Code-mode agent sessions showed flat operation summaries instead of the Calling N tools activity peek.

## Root cause

The `ExecuteCode` view grouped workspace operations by label and rendered them independently of the ordinary live tool group.

## Fix

In `CodeExecutionToolCall.tsx`, observed operations feed `LiveToolGroup` as compact rows. Unfinished rows become Outcome unknown when the turn ends.

## How it was found

_not recorded_

## Prevention

`ToolCallPart.test.tsx` covers reveal during live activity and collapse after it settles.

## Prior art

- [#8384](https://github.com/macro-inc/macro/pull/8384): Added SDK operations to inline activity.
