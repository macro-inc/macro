---
pr: 4591
title: "fix(soup): prefetch next page within a viewport of the bottom and show a loading indicator"
date: 2026-07-08
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): prefetch next page within a viewport of the bottom and show a loading indicator

[#4591](https://github.com/macro-inc/macro/pull/4591), merged 2026-07-08.

## Symptom

Scrolling to the end of Soup could stall on a slow connection without feedback that a new page was coming.

## Root cause

`SoupList` waited until the scroll offset reached a fixed distance from the bottom before requesting another page.

## Fix

Trigger pagination within one viewport of the bottom or the configured minimum distance, whichever is larger. Show a Loading more row while the next page is fetching.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
