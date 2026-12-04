---
pr: 4111
title: "fix(sidebar): apply inbox account selection on the first click"
date: 2026-06-16
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(sidebar): apply inbox account selection on the first click

[#4111](https://github.com/macro-inc/macro/pull/4111), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The mail SoupViewContextProvider persists across content swaps within a split, so the once-at-mount inbox-filter registration never ran for a split that mounted as a non-mail view — clicking a sidebar inbox row then queued a filter that was never consumed. Making the registration a reactive createEffect (un)registers as the mail list is shown and flushes the queued filter, so a sidebar inbox selection applies on the first click.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
