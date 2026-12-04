---
pr: 2936
title: "fix(soup): email calendar view not loading items"
date: 2026-04-29
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
severity: user-facing
source: enriched
---

# fix(soup): email calendar view not loading items

[#2936](https://github.com/macro-inc/macro/pull/2936), merged 2026-04-29.

## Symptom

The email calendar view omitted items outside the inbox.

## Root cause

Its preset in `soup-filter-presets.ts` requested `emailView: 'inbox'`.

## Fix

Change the calendar preset to request `emailView: 'all'`. Calendar queries can then include items outside the inbox.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
