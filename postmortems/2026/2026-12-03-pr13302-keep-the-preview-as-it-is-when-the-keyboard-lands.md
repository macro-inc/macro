---
pr: 13302
title: "fix(home): keep the preview as it is when the keyboard lands on the item it shows"
date: 2026-12-03
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/home-view-context.test.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(home): keep the preview as it is when the keyboard lands on the item it shows

[#13302](https://github.com/macro-inc/macro/pull/13302), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In Home's email preview with one of the thread's buttons focused, Home on the first row (or End on the last) and then n dropped focus to the page until the next click. Home or End on the highlighted row still reports that row, so Home asked the preview it already showed to locate the item afresh; that clears the preview frame's record that the person is working inside it, and the frame then sent n's focus move into the thread to the page. A preview that follows the keyboard onto the item it already shows now leaves it as it is, while a click or Enter still locates the item again.

The new cases extend Home's existing view-context test; the list suite's Home case runs on a stand-in preview without the preview frame, so it can't show the focus drop, which was checked on the preview build instead.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/home-view-context.test.tsx`

## Prior art

_not recorded_
