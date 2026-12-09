---
pr: 6915
title: "fix(calendar): select the reminded instance when opening a calendar notification"
date: 2026-09-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/inbox-view/inbox-preview-navigation.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: enriched
---

# fix(calendar): select the reminded instance when opening a calendar notification

[#6915](https://github.com/macro-inc/macro/pull/6915), merged 2026-09-24.

## Symptom

Opening a recurring event reminder in Inbox could show the wrong calendar day and select no occurrence.

## Root cause

`inbox-preview-navigation.ts` wrote the row's series time into the URL instead of resolving the reminder's occurrence time.

## Fix

Inbox preview navigation calls `calendarEventTimeForEntity` from `next-soup/utils.ts`. The shared resolver prefers the reminder's instance for both routing and calendar focus.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts` checks that the reminder's occurrence survives round-tripping through the Inbox preview route.

## Prior art

None found.
