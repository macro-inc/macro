---
pr: 10558
title: "fix(chat): skip messages that only looked up tools"
date: 2026-11-12
area: "chat"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessage.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessage.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/ChatMessages.tsx"
severity: user-facing
source: backfilled
---

# fix(chat): skip messages that only looked up tools

[#10558](https://github.com/macro-inc/macro/pull/10558), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In chat, the agent's tool lookups (`DescribeCodeTools`, `ReadCodeDocs`, `SearchTools`, `LoadTools`) render nothing. A stored assistant message made only of those calls and their results still drew an empty bubble, with its copy and edit buttons.

## Fix

A message whose parts are all tool lookups or their results counts as empty. `AssistantMessage` and the streaming check in `ChatMessages` use the same helper, so the message isn't rendered at all. A message that also has text or other tool calls renders as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/component/message/AssistantMessage.test.tsx`

## Prior art

_not recorded_
