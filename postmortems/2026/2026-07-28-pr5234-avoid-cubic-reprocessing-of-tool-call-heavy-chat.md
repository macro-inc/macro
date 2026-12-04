---
pr: 5234
title: "fix(ai): avoid cubic reprocessing of tool-call-heavy chat streams"
date: 2026-07-28
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/message/ChatMessages.tsx"
  - "apps/web/src/lib/core/component/AI/util/message.test.ts"
  - "apps/web/src/lib/core/component/AI/util/message.ts"
severity: user-facing
source: backfilled
---

# fix(ai): avoid cubic reprocessing of tool-call-heavy chat streams

[#5234](https://github.com/macro-inc/macro/pull/5234), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #5212: asChatMessage copied its whole accumulated parts array on every stream item (cheap for plain text since it all merges into one entry, but O(n^2) for tool calls, which never merge), and was re-invoked on the whole stream from 4 unmemoized call sites on every incoming chunk — compounding into O(n^3) and explaining why streams with several tool calls stayed slow after the first fix (macro-2039).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/util/message.test.ts`

## Prior art

_not recorded_
