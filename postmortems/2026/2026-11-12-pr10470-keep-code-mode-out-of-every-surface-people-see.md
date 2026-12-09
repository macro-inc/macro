---
pr: 10470
title: "fix(agents): keep code mode out of every surface people see"
date: 2026-11-12
area: "agents"
crates:
  - "agent_fold"
  - "agent_harness"
  - "folds"
  - "prompt"
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CodeMode.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CodeMode.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/LoadTools.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/SearchTools.tsx"
  - "crates/agent_harness/src/domain/notifications.rs"
  - "crates/agent_harness/src/domain/notifications/test.rs"
  - "crates/agent_harness/src/outbound/channel_announcer.rs"
  - "crates/agent_harness/src/outbound/channel_announcer/test.rs"
  - "crates/agent_harness/src/outbound/tool_approvals.rs"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/model/segment.rs"
  - "crates/folds/agent_fold/src/domain/model/segment/code_execution.rs"
  - "crates/folds/agent_fold/src/domain/model/segment/test.rs"
  - "crates/prompt/src/code_mode.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): keep code mode out of every surface people see

[#10470](https://github.com/macro-inc/macro/pull/10470), merged 2026-11-12.

## Symptom

Agent transcripts, chat, channel notices, and approval notifications could expose tool discovery and raw code-mode implementation details.

## Root cause

The agent fold and presentation layers treated internal tool lookups and execution as visible activity and surfaced their original names or output.

## Fix

The fold and web renderers suppress code-mode support calls and summarize execution as workspace activity. The harness uses workspace-oriented text for approval notices, and the prompt guidance applies the same language to agent replies.

## How it was found

_not recorded_

## Prevention

`crates/folds/agent_fold/src/domain/model/segment/test.rs`, the harness notification and channel-announcer tests, and web `ToolCallPart.test.tsx`, `AssistantMessageParts.test.tsx`, and `CodeMode.test.tsx` cover the affected outputs.

## Prior art

- [#8384](https://github.com/macro-inc/macro/pull/8384): Added user-facing workspace operations to inline activity.
