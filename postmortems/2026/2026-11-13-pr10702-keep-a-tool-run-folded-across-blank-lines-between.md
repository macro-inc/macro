---
pr: 10702
title: "fix(agents): keep a tool run folded across blank lines between calls"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/activity-turn.ts"
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/state/tool-groups.test.ts"
  - "apps/web/src/features/block-agent/state/tool-groups.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): keep a tool run folded across blank lines between calls

[#10702](https://github.com/macro-inc/macro/pull/10702), merged 2026-11-13.

## Symptom

A single sequence of tool calls could split into adjacent Used tools groups, leaving neighboring thoughts as loose rows.

## Root cause

`segmentParts` treated whitespace-only text as prose even though the session fold ignored it.

## Fix

Let blank text join existing tool runs and filter it from the rendered group in `AgentMessage.tsx`. Blank text alone does not create a group.

## How it was found

_not recorded_

## Prevention

Updated grouping and transcript cases in `tool-groups.test.ts` and `AgentMessage.test.tsx`.

## Prior art

- [#10468](https://github.com/macro-inc/macro/pull/10468): Grouped code-mode steps by segment in the same transcript path.
