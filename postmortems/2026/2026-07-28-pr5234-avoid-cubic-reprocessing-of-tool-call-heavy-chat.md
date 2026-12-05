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
source: enriched
---

# fix(ai): avoid cubic reprocessing of tool-call-heavy chat streams

[#5234](https://github.com/macro-inc/macro/pull/5234), merged 2026-07-28.

## Symptom

Chat streams with several tool calls stayed slow as responses accumulated.

## Root cause

`asChatMessage` copied its parts array for every stream item. Unmerged tool calls grew that accumulator, and four readers reprocessed the full stream for each update.

## Fix

`util/message.ts` builds the message parts in place. `ChatMessages.tsx` memoizes conversion so its readers share one result per stream update.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/AI/util/message.test.ts` covers text merging, separate tool parts, and processing a long stream of tool calls.

## Prior art

- [#5212](https://github.com/macro-inc/macro/pull/5212): addressed an earlier stage of the same chat streaming slowdown.
