---
pr: 2956
title: "fix(soup): search list going blank on scroll"
date: 2026-04-29
area: "soup"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/call.tsx"
severity: user-facing
source: enriched
---

# fix(soup): search list going blank on scroll

[#2956](https://github.com/macro-inc/macro/pull/2956), merged 2026-04-29.

## Symptom

Scrolling the Soup search list could make it go blank when a call result entered view.

## Root cause

Both call row variants in `entity/src/composed/list-entity/call.tsx` rendered `CallChannelName` without a local suspense boundary.

## Fix

Wrap `CallChannelName` in `Suspense` in both `CallNarrowBody` and `CallWideContent`. The rest of the list can remain rendered when the channel name suspends.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
