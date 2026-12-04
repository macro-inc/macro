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
source: backfilled
---

# fix(chat): exclude SendEmail from tool activity grouping

[#5137](https://github.com/macro-inc/macro/pull/5137), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

SendEmail suspends chat on an interactive send/cancel compose UI, so it's now excluded from the collapsible tool-activity group like DisplayResults, instead of getting stuck collapsed with other tool calls (macro-2605).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
