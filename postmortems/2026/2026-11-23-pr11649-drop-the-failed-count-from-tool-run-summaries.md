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
source: backfilled
---

# fix(agents): drop the failed count from tool run summaries

[#11649](https://github.com/macro-inc/macro/pull/11649), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

A settled run of agent tool calls read **Used N tools · N failed**, with the count in the failure color. It showed in channel replies and in the agent session view. Agents routinely retry a failed call and recover, so the red count read as if the reply itself had failed and drew the eye when nothing was wrong.

Task: MACRO-6279

## Fix

- `agent-activity/components/activity-summary.tsx` (channel replies) and `block-agent/ui/ToolGroup.tsx` (session view) now show only **Used N tools**. Each failed step keeps its own **Failed** or **Timed out** label once the run is opened.
- Removed the failure tally that only fed that suffix: the `failed` sum in `AgentMessage.tsx`, `failures` in `views/code-execution-record.ts`, and `programFailures` with its test in `state/code-execution.ts`.
- Updated unit tests, the `activity.browser.e2e.ts` settled-row assertion (and dropped its narrow-row check, which only guarded the suffix), the debug Gallery and progress playground, `browser-test/README.md`, and the channels and AI chat agent guides.

Proved by running the updated unit and browser tests against main's source (they fail on the red count) and the branch (85/85 unit, 4/4 browser), plus recorded main-vs-branch runs of both summary rows in Chromium: https://claude.ai/artifact/GS9W5xqfewgtg3aEfwSi27

Reviewed took 1 round with gpt-6.2-sol. Verdict: approved

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-activity/agent-activity.test.tsx`
- `apps/web/src/features/block-agent/browser-test/README.md`
- `apps/web/src/features/block-agent/browser-test/activity.browser.e2e.ts`
- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/state/code-execution.test.ts`
- `apps/web/src/features/block-agent/ui/ToolGroup.test.tsx`

## Prior art

_not recorded_
