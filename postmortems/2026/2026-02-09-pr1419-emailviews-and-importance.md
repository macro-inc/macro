---
pr: 1419
title: "fix(soup): emailViews and importance"
date: 2026-02-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filters.ts"
severity: user-facing
source: enriched
---

# fix(soup): emailViews and importance

[#1419](https://github.com/macro-inc/macro/pull/1419), merged 2026-02-09.

## Symptom

Signal and Noise inboxes paginated through emails outside the active view, slowing loads in some inboxes.

## Root cause

In `js/app/packages/app/component/next-soup/filters/filters.ts`, `buildDssFiltersRequest` requested the all-mail view for both filters. Filtering happened on the client after fetching.

## Fix

Request the inbox email view for Signal and Noise, passing `importance: true` for Signal and `false` for Noise. Other views keep the all-mail request without an importance filter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1316](https://github.com/macro-inc/macro/pull/1316): introduced the importance parameter used by the request.
