---
pr: 7298
title: "fix(comments): show dates on discussion and comment timestamps"
date: 2026-10-01
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/ChannelMessage.tsx"
  - "apps/web/src/lib/core/tests/date.test.ts"
  - "apps/web/src/lib/core/util/date.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(comments): show dates on discussion and comment timestamps

[#7298](https://github.com/macro-inc/macro/pull/7298), merged 2026-10-01.

## Symptom

Older document and project discussion messages showed only a time, making them look current.

## Root cause

The regular message layout always requested time-only formatting. `formatDate` also used elapsed weeks for its weekday cutoff.

## Fix

Request date-and-time formatting for non-channel discussions in `ChannelMessage.tsx`. In `core/util/date.ts`, compute the seven-day cutoff using calendar days in the display timezone.

## How it was found

_not recorded_

## Prevention

`core/tests/date.test.ts` covers a prior-week message with a later time of day and the display timezone boundary.

## Prior art

None found.
