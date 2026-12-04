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
source: backfilled
---

# fix(agents): restore peek window for code-mode SDK activity

[#8531](https://github.com/macro-inc/macro/pull/8531), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

In code-mode sessions, many workspace ops run inside one `ExecuteCode` call. That path rendered aggregated “N completed · M running” label rows instead of the **Calling N tools** peek window, so live tool traffic no longer collapsed into the five-row scrolling window. Seen on [Collect Customer Task Feedback](https://macro.com/app/agent/01a1643a-bddb-7339-9804-bef208979a57) ([MACRO-3962](https://macro.com/app/task/01a1644c-8b06-7212-877a-ae83b4f8103a)).

## Fix

```
Before: ExecuteCode → activity grouped by label → flat ToolCards
After:  ExecuteCode → LiveToolGroup peek → one ToolCard per observed op
```

`ExecuteCode` stays outside ordinary transcript tool groups (`rendersOwnView`) so its activity peek and recorded results stay visible; only the observed SDK ops use the peek window.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`

## Prior art

_not recorded_
