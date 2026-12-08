---
pr: 6942
title: "fix(web): smooth agent tool grouping and collapse animations"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/component/parts/SubagentToolCall.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/primitives/tool-group-disclosure.test.ts"
  - "apps/web/src/features/block-agent/primitives/tool-group-disclosure.ts"
  - "apps/web/src/features/block-agent/state/tool-groups.test.ts"
  - "apps/web/src/features/block-agent/state/tool-groups.ts"
  - "apps/web/src/features/block-agent/ui/ToolGroup.test.tsx"
  - "apps/web/src/features/block-agent/ui/ToolGroup.tsx"
  - "apps/web/src/features/block-agent/views/LiveToolGroup.test.tsx"
  - "apps/web/src/features/block-agent/views/LiveToolGroup.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(web): smooth agent tool grouping and collapse animations

[#6942](https://github.com/macro-inc/macro/pull/6942), merged 2026-09-25.

## Symptom

Agent tool groups could animate unevenly as tools became active or collapsed.

## Root cause

The renderer inferred live state from the group's position at the end of the message and did not track the specific active tool index.

## Fix

Use `LiveToolGroup` and pass the active part index from `AgentMessage.tsx`. Give rendered tool rows a stable minimum height and update disclosure and group handling.

## How it was found

_not recorded_

## Prevention

Add or update coverage in `AgentMessage.test.tsx`, `tool-group-disclosure.test.ts`, `tool-groups.test.ts`, `ToolGroup.test.tsx` and `LiveToolGroup.test.tsx`.

## Prior art

None found.
