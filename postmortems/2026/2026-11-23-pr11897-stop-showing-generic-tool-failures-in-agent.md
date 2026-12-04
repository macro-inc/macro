---
pr: 11897
title: "fix(agents): stop showing generic tool failures in agent transcripts"
date: 2026-11-23
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agent-activity/agent-activity.test.tsx"
  - "apps/web/src/features/agent-activity/agent-activity.tsx"
  - "apps/web/src/features/agent-activity/agent-typing.test.tsx"
  - "apps/web/src/features/agent-activity/agent-typing.tsx"
  - "apps/web/src/features/agent-activity/components/activity-rows.tsx"
  - "apps/web/src/features/agent-activity/components/activity-summary.tsx"
  - "apps/web/src/features/agent-activity/core/unnamed-outcomes.test.ts"
  - "apps/web/src/features/agent-activity/core/unnamed-outcomes.ts"
  - "apps/web/src/features/agent-activity/debug/ProgressPlayground.tsx"
  - "apps/web/src/features/agent-activity/queries/code-activity.ts"
  - "apps/web/src/features/block-agent/browser-test/README.md"
  - "apps/web/src/features/block-agent/browser-test/activity.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/channel-reply.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/channel-reply.html"
  - "apps/web/src/features/block-agent/browser-test/channel-reply.tsx"
  - "apps/web/src/features/block-agent/browser-test/subagent.browser.e2e.ts"
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/EditToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ElicitationPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/ExchangeToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/OutputToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/PathsToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/SearchToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/SubagentToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/TerminalToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/UserToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/shared.ts"
  - "apps/web/src/features/block-agent/state/section-steps.test.ts"
  - "apps/web/src/features/block-agent/state/section-steps.ts"
  - "apps/web/src/features/block-agent/ui/FoldedTerminal.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.test.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.tsx"
  - "apps/web/src/features/block-agent/ui/ToolGroup.tsx"
  - "apps/web/src/features/block-agent/views/CodeExecutionPart.tsx"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(agents): stop showing generic tool failures in agent transcripts

[#11897](https://github.com/macro-inc/macro/pull/11897), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Agent transcripts decorated every failed tool call: a red **Failed** beside
the row (for example a review tool call), and a red ` · 2 failed` on the
`Used N tools` summary. A tool failing is usually something the agent
recovers from, or explains in its reply when it can't. The generic labels
alarm people without telling them anything they can act on.

## Fix

Only presentation changes. The fold, `ToolUsePart.status`, and the
`data-tool-status` / `data-status` attributes still carry every failure, and
existing spans and logs are untouched, so failures stay visible to us.

```
before                                  after
Used 74 tools · 2 failed  (red)         Used 74 tools
  Update draft  Failed    (red)           Update draft      data-tool-status="failed"
  Workspace activity  Timed out (red)     Workspace activity data-tool-status="failed"
live line: "A step failed"              live line stays on the previous step
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-activity/agent-activity.test.tsx`
- `apps/web/src/features/agent-activity/agent-typing.test.tsx`
- `apps/web/src/features/agent-activity/core/unnamed-outcomes.test.ts`
- `apps/web/src/features/block-agent/browser-test/README.md`
- `apps/web/src/features/block-agent/browser-test/activity.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/channel-reply.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/channel-reply.html`
- `apps/web/src/features/block-agent/browser-test/channel-reply.tsx`
- `apps/web/src/features/block-agent/browser-test/subagent.browser.e2e.ts`
- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`
- `apps/web/src/features/block-agent/state/section-steps.test.ts`
- `apps/web/src/features/block-agent/ui/ToolCard.test.tsx`

## Prior art

_not recorded_
