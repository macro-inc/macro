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
source: enriched
---

# fix(agents): say how far an unnamed workspace step got

[#11398](https://github.com/macro-inc/macro/pull/11398), merged 2026-11-19.

## Symptom

An unnamed agent activity row and its live summary repeated Working in your workspace without reflecting whether the step finished or failed.

## Root cause

The fold and chat fallback used generic copy before operations were named, and the status-line prompt repeated it as an example.

## Fix

The activity fold and `CodeMode.tsx` derive fallback copy from the step receipt status. `AssistantMessageParts.tsx` uses the same labels for collapsed activity, and the summarizer prompt drops the repeated phrase.

## How it was found

_not recorded_

## Prevention

`agent_fold/src/domain/model/segment/test.rs`, `CodeMode.test.tsx`, `AssistantMessageParts.test.tsx`, and `activity_summarizer/test.rs` cover the labels and prompt.

## Prior art

None found.
