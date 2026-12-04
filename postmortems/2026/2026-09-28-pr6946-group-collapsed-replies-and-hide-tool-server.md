---
pr: 6946
title: "fix(web): group collapsed replies and hide tool server labels"
date: 2026-09-28
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ElicitationPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/ExchangeToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/shared.ts"
  - "apps/web/src/features/channel/StandaloneThread/Replies.tsx"
  - "apps/web/src/features/channel/StandaloneThread/Root.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-replies-fetch-gate.ts"
  - "apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts"
  - "apps/web/src/features/channel/Thread/tests/thread-reply-indicator-helpers.test.ts"
  - "apps/web/src/features/channel/Thread/tests/visible-reply-count.test.ts"
  - "apps/web/src/features/channel/Thread/utils/thread-reply-indicator-helpers.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/McpToolCall.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(web): group collapsed replies and hide tool server labels

[#6946](https://github.com/macro-inc/macro/pull/6946), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`
- `apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts`
- `apps/web/src/features/channel/Thread/tests/thread-reply-indicator-helpers.test.ts`
- `apps/web/src/features/channel/Thread/tests/visible-reply-count.test.ts`

## Prior art

_not recorded_
