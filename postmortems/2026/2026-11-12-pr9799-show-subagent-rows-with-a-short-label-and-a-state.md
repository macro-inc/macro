---
pr: 9799
title: "fix(agents): show subagent rows with a short label and a state, not the raw brief"
date: 2026-11-12
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/subagent.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/subagent.html"
  - "apps/web/src/features/block-agent/browser-test/subagent.tsx"
  - "apps/web/src/features/block-agent/component/parts/SubagentToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/ui/TextShimmer.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Subagent.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Subagent.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): show subagent rows with a short label and a state, not the raw brief

[#9799](https://github.com/macro-inc/macro/pull/9799), merged 2026-11-12.

## Symptom

Subagent tool rows displayed a clipped delegation brief and did not consistently show a finished state.

## Root cause

The session and chat renderers used the raw brief as the row heading, and the shared row layout did not ellipsize long titles correctly.

## Fix

Use a description or the first instruction line as the heading and show Running, Done, or Failed in `SubagentToolCall.tsx` and `Subagent.tsx`. Put the full instructions and result behind the disclosure and update shared title truncation.

## How it was found

_not recorded_

## Prevention

Add unit coverage in `ToolCallPart.test.tsx` and `Subagent.test.tsx` and browser coverage in `features/block-agent/browser-test/subagent.browser.e2e.ts`.

## Prior art

None found.
