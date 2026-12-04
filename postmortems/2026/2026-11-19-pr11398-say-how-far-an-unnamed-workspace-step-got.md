---
pr: 11398
title: "fix(agents): say how far an unnamed workspace step got"
date: 2026-11-19
area: "agents"
crates:
  - "agent_fold"
  - "agent_session"
  - "folds"
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/activity-turn.ts"
  - "apps/web/src/features/block-agent/browser-test/activity.browser.e2e.ts"
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx"
  - "apps/web/src/features/block-agent/state/section-steps.test.ts"
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CodeMode.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CodeMode.tsx"
  - "crates/agent_session/src/outbound/activity_summarizer/test.rs"
  - "crates/agent_session/src/outbound/activity_summarizer_prompt.md"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/model.rs"
  - "crates/folds/agent_fold/src/domain/model/segment.rs"
  - "crates/folds/agent_fold/src/domain/model/segment/code_execution.rs"
  - "crates/folds/agent_fold/src/domain/model/segment/test.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): say how far an unnamed workspace step got

[#11398](https://github.com/macro-inc/macro/pull/11398), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

While an agent's code-mode program runs, nothing knows which workspace
operations it is doing yet, so its activity row read "Working in your
workspace". The live status-line prompt offered the same phrase as its
example, so the summarizer repeated it for every running program. The
line said nothing about the work and read oddly.

## Fix

- Code-execution rows with no named operations now say only how far the
  step got: **Working on it**, **Finished a step**, **A step failed**, or
  **Step interrupted** (its turn ended first, or the program was
  cancelled). This covers the fold (shared by the server and the web) and
  the AI chat fallbacks, including the collapsed activity preview.
- A program that throws, times out or is cancelled still returns a
  receipt, so its call completes. The fold and the chat fallback read the
  receipt's status, so such a program never reads as a finished step.
- The summarizer prompt says those labels name nothing. When the newest
  step is one of them, it keeps the previous line or names the earlier
  steps' subject, and falls back to "Working on it…" only when nothing is
  known. A test keeps the prompt in step with the fold's labels
  (`UNNAMED_STEP_LABELS`).
- The activity replay and its browser check use the new labels. The agent
  guide and the fold's `AGENTS.md` are updated.

Agent task: https://macro.com/app/task/01a1f0aa-ebf0-7915-95ac-ef41d7135fe8

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/activity-turn.ts`
- `apps/web/src/features/block-agent/browser-test/activity.browser.e2e.ts`
- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx`
- `apps/web/src/features/block-agent/state/section-steps.test.ts`
- `apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/CodeMode.test.tsx`

## Prior art

_not recorded_
