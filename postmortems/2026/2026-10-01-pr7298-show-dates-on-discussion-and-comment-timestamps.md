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
source: backfilled
---

# fix(comments): show dates on discussion and comment timestamps

[#7298](https://github.com/macro-inc/macro/pull/7298), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Discussion and comment headers displayed only the time, making last week's replies look like they were posted today. Show dates alongside times for document and project discussions while preserving regular channels' date dividers and time-only headers.

Use calendar days in the display timezone for the shared date formatter's seven-day cutoff. A September 24 comment at 4:37 PM now displays `09/24/26 at 4:37 PM` on October 1 at 1:08 PM, rather than the ambiguous `Thursday at 4:37 PM`.

Validation:
- `just check` passed.
- Date utility and channel date-divider suites passed (59 tests), including regressions for last week's later time of day and timezone boundaries.
- Browser-verified discussion roots, anchored comments, and replies show dates; regular channels retain date dividers and time-only headers.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/tests/date.test.ts`

## Prior art

_not recorded_
