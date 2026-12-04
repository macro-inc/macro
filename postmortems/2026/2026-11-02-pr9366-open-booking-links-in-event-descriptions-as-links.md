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
source: enriched
---

# fix(calendar): open booking links in event descriptions as links

[#9366](https://github.com/macro-inc/macro/pull/9366), merged 2026-11-02.

## Symptom

Clicking Manage this booking in a calendar event description could open a file viewer that returned Resource not found.

## Root cause

`parseMacroAppLink` treated every app path with a type and ID as an entity route, including booking pages.

## Fix

`calendar-description.ts` checks the route type against registered blocks and aliases. Other app links open normally and keep their URL fragments.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/utils/calendar-description.test.ts` checks that booking links remain ordinary anchors.

## Prior art

- [#6130](https://github.com/macro-inc/macro/pull/6130): added entity mention handling to event descriptions.
