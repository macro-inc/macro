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
source: enriched
---

# fix(agents): show Claude Code task reports as system rows, not prompts

[#9065](https://github.com/macro-inc/macro/pull/9065), merged 2026-10-28.

## Symptom

Background task reports in native Claude Code sessions appeared as user prompt bubbles containing raw XML.

## Root cause

`claude_fold` forwarded task notification lines as user chunks without carrying their `origin.kind` into the folded metadata.

## Fix

`claude_fold` preserves the origin, and `agent_fold` classifies tagged reports into task notification parts. `TaskNotificationPart.tsx` renders them as compact action rows in the agent response.

## How it was found

_not recorded_

## Prevention

`crates/folds/agent_fold/src/domain/test/task_notifications.rs` tests classification. `apps/web/src/features/block-agent/browser-test/notifications.browser.e2e.ts` and `component/parts/TaskNotificationPart.test.tsx` cover rendering.

## Prior art

None found.
