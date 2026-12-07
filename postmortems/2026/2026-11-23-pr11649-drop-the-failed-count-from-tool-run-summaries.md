---
pr: 11649
title: "fix(agents): drop the failed count from tool run summaries"
date: 2026-11-23
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-activity/agent-activity.test.tsx"
  - "apps/web/src/features/agent-activity/components/activity-summary.tsx"
  - "apps/web/src/features/agent-activity/debug/ProgressPlayground.tsx"
  - "apps/web/src/features/block-agent/browser-test/README.md"
  - "apps/web/src/features/block-agent/browser-test/activity.browser.e2e.ts"
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/state/code-execution.test.ts"
  - "apps/web/src/features/block-agent/state/code-execution.ts"
  - "apps/web/src/features/block-agent/ui/ToolGroup.test.tsx"
  - "apps/web/src/features/block-agent/ui/ToolGroup.tsx"
  - "apps/web/src/features/block-agent/views/code-execution-record.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(agents): drop the failed count from tool run summaries

[#11649](https://github.com/macro-inc/macro/pull/11649), merged 2026-11-23.

## Symptom

Settled tool runs in channel replies and agent sessions showed a red failure tally even when the agent recovered.

## Root cause

The summary components counted failed calls separately and rendered the count as a failure suffix.

## Fix

Remove the suffix from `activity-summary.tsx` and `ToolGroup.tsx` and delete the tally from the execution state. Expanded steps still show their individual failure or timeout status.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/agent-activity/agent-activity.test.tsx`, `features/block-agent/component/AgentMessage.test.tsx`, and `browser-test/activity.browser.e2e.ts` for settled summaries.

## Prior art

- [#10468](https://github.com/macro-inc/macro/pull/10468): It grouped execution steps into the tool summaries.
