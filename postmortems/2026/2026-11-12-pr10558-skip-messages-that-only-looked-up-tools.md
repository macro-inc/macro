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
source: enriched
---

# fix(chat): skip messages that only looked up tools

[#10558](https://github.com/macro-inc/macro/pull/10558), merged 2026-11-12.

## Symptom

A stored assistant message with only hidden tool lookups rendered an empty bubble and visible message actions.

## Root cause

The part renderer skipped lookup activity, but the message emptiness check still counted those parts.

## Fix

The assistant message and streaming list share a check for lookup-only content. `AssistantMessageParts.tsx` uses the same lookup predicate, while mixed messages still render their visible parts.

## How it was found

_not recorded_

## Prevention

`AssistantMessage.test.tsx` covers lookup-only and mixed messages.

## Prior art

None found.
