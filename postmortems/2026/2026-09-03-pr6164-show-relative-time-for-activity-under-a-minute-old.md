---
pr: 6164
title: "fix(inbox): show relative time for activity under a minute old"
date: 2026-09-03
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/views/inbox/utils.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): show relative time for activity under a minute old

[#6164](https://github.com/macro-inc/macro/pull/6164), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The inbox activity badge rendered an absolute clock time ("10:09 AM") for rows under 60 seconds old instead of a relative indicator, so a just-created task looked out of place next to "9m"/"25m" siblings. It now shows "now" for the under-a-minute case, consistent with the compact scale.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
