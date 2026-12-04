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
source: backfilled
---

# fix(agents): keep code mode out of every surface people see

[#10470](https://github.com/macro-inc/macro/pull/10470), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

People should never see that an agent works by writing and running code. Several surfaces still exposed it:

- **Session view and chat:** rows for the agent's own tool lookups (`DescribeCodeTools`, `ReadCodeDocs`, "Search tools for…"), plus a "Run code" row that opened to the raw result.
- **Channel replies:** "Execute code" steps.
- **Thread notices and the owner's approval notification:** both named `ExecuteCode`.
- **The agent's own replies:** it could narrate its programs and the SDK.

## Fix

- **Agent fold:** tool lookups (`DescribeCodeTools`, `ReadCodeDocs`, `SearchTools`, `LoadTools`) belong to no segment and make no row, like thoughts. A code run with no observed workspace steps reads as **Working / Worked in your workspace**, or **Workspace step failed**.
- **Session view:** `ToolCallPart` renders nothing for those lookups (`state/code-mode-support.ts`).
- **Chat:**
  - The lookup renderers render nothing, and the activity group neither counts nor previews them.
  - The `ExecuteCode` fallback reads as workspace work, with no program or JSON.
- **Thread notice and approval notification:** a held code run asks to allow, or to work in, the person's workspace instead of naming `ExecuteCode`.
- **Agent instructions:** when the agent describes its own work, it never mentions code, programs, scripts, the SDK, requests or tool names, and it never shows the code it ran. It still helps normally when someone asks it for code or about the SDK.
- **Docs:** the AI chat guide and the fold guide record the rule.

The tool-call grouping and count, and the status-line prompt rule, ship in the companion tool-call UI change. Routine code steps are a separate feature and are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`
- `apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/CodeMode.test.tsx`

## Prior art

_not recorded_
