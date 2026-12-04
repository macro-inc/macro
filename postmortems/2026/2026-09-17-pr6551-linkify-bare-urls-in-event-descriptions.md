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
source: enriched
---

# fix(calendar): linkify bare urls in event descriptions

[#6551](https://github.com/macro-inc/macro/pull/6551), merged 2026-09-17.

## Symptom

Bare URLs in plain-text calendar descriptions appeared as inert text.

## Root cause

The description sanitizer did not linkify URLs in text nodes before rendering.

## Fix

In `calendar-description.ts`, `sanitizeCalendarDescription` applies the editor's common-TLD autolinker to text nodes. The detail view's existing anchor styling and handler open the resulting links.

## How it was found

_not recorded_

## Prevention

`calendar-description.test.ts` checks that bare URLs render as anchors.

## Prior art

- [#6130](https://github.com/macro-inc/macro/pull/6130): Added the event-description anchor handling reused by the fix.
