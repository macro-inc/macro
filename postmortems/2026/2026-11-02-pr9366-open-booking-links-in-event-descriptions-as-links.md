---
pr: 9366
title: "fix(calendar): open booking links in event descriptions as links"
date: 2026-11-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/utils/calendar-description.test.ts"
  - "apps/web/src/features/calendar/utils/calendar-description.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): open booking links in event descriptions as links

[#9366](https://github.com/macro-inc/macro/pull/9366), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

A booking event's description includes a "Manage this booking" link to `/app/booking/<id>#<token>`. Clicking it from the event details panel opened the booking id in the file viewer: the description click handler treated every `/app/<word>/<id>` URL as an entity, so the app requested `/dss/documents/<booking id>`, got a 404, and showed "Resource not found".

## Fix

- `parseMacroAppLink` only recognizes `/app/<block>/<id>` links whose first segment is a registered block or block alias.
- Other app pages, such as booking links, fall through to `openExternalUrl`, which keeps the private fragment. The description editor also no longer turns them into mention pills.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/calendar-description.test.ts`

## Prior art

_not recorded_
