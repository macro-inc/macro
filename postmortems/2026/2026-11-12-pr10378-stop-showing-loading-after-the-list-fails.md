---
pr: 10378
title: "fix(saved-views): stop showing loading after the list fails"
date: 2026-11-12
area: "saved-views"
crates:
  - "web"
paths:
  - "apps/web/src/features/saved-views/queries/saved-views.test.ts"
  - "apps/web/src/features/saved-views/queries/saved-views.ts"
severity: user-facing
source: enriched
---

# fix(saved-views): stop showing loading after the list fails

[#10378](https://github.com/macro-inc/macro/pull/10378), merged 2026-11-12.

## Symptom

Email and Tasks sidebars showed “Loading views…” alongside the retry message after the saved views request failed.

## Root cause

`useSavedViews` compared missing result data to the current viewer, so its viewer-mismatch loading condition remained true on error.

## Fix

`saved-views.ts` stops reporting loading when the list query has failed. The retry state can then display by itself.

## How it was found

A report and the new unit regression reproduced simultaneous error and loading states.

## Prevention

`apps/web/src/features/saved-views/queries/saved-views.test.ts` checks that an errored query is no longer loading.

## Prior art

None found.
