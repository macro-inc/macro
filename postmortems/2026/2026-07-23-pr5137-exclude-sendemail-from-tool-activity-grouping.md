---
pr: 5137
title: "fix(chat): exclude SendEmail from tool activity grouping"
date: 2026-07-23
area: "chat"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/message/AssistantMessageParts.tsx"
severity: user-facing
source: enriched
---

# fix(chat): exclude SendEmail from tool activity grouping

[#5137](https://github.com/macro-inc/macro/pull/5137), merged 2026-07-23.

## Symptom

The email send or cancel composer could be hidden inside a collapsed tool group while chat waited for a choice.

## Root cause

The assistant message renderer grouped `SendEmail` with other tool calls.

## Fix

Add `SendEmail` to `STANDALONE_TOOLS` in `AssistantMessageParts.tsx`. Its interactive UI now renders outside the collapsible group.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
