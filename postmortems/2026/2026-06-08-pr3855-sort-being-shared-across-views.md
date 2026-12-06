---
pr: 3855
title: "fix(soup): sort being shared across views"
date: 2026-06-08
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): sort being shared across views

[#3855](https://github.com/macro-inc/macro/pull/3855), merged 2026-06-08.

## Symptom

Opening a Soup view without a saved sort could carry over the sort from another view.

## Root cause

`SoupViewList` restored an explicit sort but left the shared sort state alone when none was configured.

## Fix

`soup-view.tsx` resets the active sort to `updated_at` in the fallback branch. Entering a view without a saved sort restores the default.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1415](https://github.com/macro-inc/macro/pull/1415): Addressed view-specific Soup state restoration.
