---
pr: 9065
title: "fix(agents): show Claude Code task reports as system rows, not prompts"
date: 2026-10-28
area: "agents"
crates:
  - "agent_fold"
  - "claude_fold"
  - "folds"
  - "sdk"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/browser-test/main.tsx"
  - "apps/web/src/features/block-agent/browser-test/notifications.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/session.ts"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/component/parts/TaskNotificationPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/TaskNotificationPart.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/presentation.ts"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/Cargo.toml"
  - "crates/folds/agent_fold/src/bin/fold_jsonl.rs"
  - "crates/folds/agent_fold/src/domain/fold/state.rs"
  - "crates/folds/agent_fold/src/domain/harness/claude_code.rs"
  - "crates/folds/agent_fold/src/domain/model.rs"
  - "crates/folds/agent_fold/src/domain/model/part.rs"
  - "crates/folds/agent_fold/src/domain/model/search.rs"
  - "crates/folds/agent_fold/src/domain/model/segment.rs"
  - "crates/folds/agent_fold/src/domain/test.rs"
  - "crates/folds/agent_fold/src/domain/test/task_notifications.rs"
  - "crates/folds/claude_fold/fixtures/conversation.jsonl"
  - "crates/folds/claude_fold/src/lib.rs"
  - "crates/folds/claude_fold/src/snapshots/claude_fold__test__api_messages_snapshot.snap"
  - "crates/folds/claude_fold/src/snapshots/claude_fold__test__conversation_snapshot.snap"
  - "crates/folds/claude_fold/src/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: backfilled
---

# fix(agents): show Claude Code task reports as system rows, not prompts

[#9065](https://github.com/macro-inc/macro/pull/9065), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Macro task: MACRO-01a18417-69f8-76aa-bb48-53b62ee44dcc

When a background command, subagent, or monitor started by Claude Code finishes, Claude Code hands the agent a `<task-notification>` report as a user turn. In native Herdr sessions the transcript reader forwarded that line as an ordinary user chunk, so the session showed a prompt bubble full of raw XML (task id, tool-use id, output-file path, status, summary).

## Fix

Claude Code's transcript tags these lines with `origin: {kind: "task-notification"}`. The fold classifies on that tag, not on the text, so a person who types the same XML still sees their own prompt.

```
transcript line {type:user, origin:{kind:task-notification}, content:"<task-notification>…"}
  claude_fold ─► user_message_chunk + _meta.claudeCode.origin = "task-notification"
  agent_fold  ─► agent message part task_notification {status, summary, event}
  web         ─► one-line ActionLine row in the agent reply (red when failed)
```

Only the display changes. Claude Code's own transcript, which the agent reads, keeps the full report.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/main.tsx`
- `apps/web/src/features/block-agent/browser-test/notifications.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/session.ts`
- `apps/web/src/features/block-agent/component/parts/TaskNotificationPart.test.tsx`

## Prior art

_not recorded_
