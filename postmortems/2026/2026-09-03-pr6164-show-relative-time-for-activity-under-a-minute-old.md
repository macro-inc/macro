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
source: enriched
---

# fix(inbox): show relative time for activity under a minute old

[#6164](https://github.com/macro-inc/macro/pull/6164), merged 2026-09-03.

## Symptom

Inbox activity less than a minute old displayed an absolute clock time beside older relative timestamps.

## Root cause

`formatCompactRelativeTimestamp` called `format(date, 'p')` under 60 seconds.

## Fix

The formatter in inbox `utils.ts` returns `now` for ages under 60 seconds. Older items continue through the compact relative formatting branches.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
