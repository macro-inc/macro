---
pr: 2416
title: "fix[soup]: task assignee filter always shows user first"
date: 2026-04-07
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: enriched
---

# fix[soup]: task assignee filter always shows user first

[#2416](https://github.com/macro-inc/macro/pull/2416), merged 2026-04-07.

## Symptom

The signed-in user could be buried among other contacts in the task assignee filter.

## Root cause

The mobile and desktop filter controls mapped contacts in source order without separating the current user.

## Fix

`mobile-filter-drawer.tsx` and `unified-filter-dropdown.tsx` collect the current user's option separately. They place it after the no-assignee option and before other contacts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
