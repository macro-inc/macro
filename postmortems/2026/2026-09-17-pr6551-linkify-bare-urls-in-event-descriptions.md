---
pr: 6551
title: "fix(calendar): linkify bare urls in event descriptions"
date: 2026-09-17
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/utils/calendar-description.test.ts"
  - "apps/web/src/features/calendar/utils/calendar-description.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): linkify bare urls in event descriptions

[#6551](https://github.com/macro-inc/macro/pull/6551), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar event descriptions that arrive as plain text with bare URLs rendered as inert text — nothing to click, copy, or open. `sanitizeCalendarDescription` now wraps bare URLs in anchors, reusing the editors' `common-tlds` autolinker so real hosts like `macro.com` link while code-like tokens such as `parser.ts` do not; bare emails stay as text. The detail view's existing anchor styling and click handler (from the mention support in #6130) open them, so no rendering changes were needed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/calendar-description.test.ts`

## Prior art

_not recorded_
