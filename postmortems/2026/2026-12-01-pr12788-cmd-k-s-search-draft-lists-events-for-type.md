---
pr: 12788
title: "fix(search): Cmd+K's search draft lists events for type:calendar alone"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/queries/embedded-search.test.ts"
  - "apps/web/src/features/next-soup/queries/embedded-search.ts"
  - "apps/web/src/lib/queries/soup/graphql/first-page.goldens.json"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): Cmd+K's search draft lists events for type:calendar alone

[#12788](https://github.com/macro-inc/macro/pull/12788), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The draft compiled its base query (the Search preset) and the operators' query separately, then ANDed the two trees. Compiling shuts every target a query names no id for. The base names no calendar event, so its calendar leg was pinned to the nil id and no operator could open it again.

The draft now joins the operators' query to the base before compiling, then adds the tag tree. The Search view's feed and phone search's `mobileSearchBrowseInput` already use this composition. With the calendar seed that excludes the nil id, the calendar leg opens for `type:calendar` alone and for `type:calendar` beside another `type:`. A tag beside it still leaves events out, as on the other surfaces.

The base is now read each time the draft builds a request, instead of once when the module loads. While the calendar search flag is off, the Search preset shuts calendar events. That flag comes from PostHog and can load after the module, so a base read at load kept events shut for the whole session.

The flag read is not reactive, so a flag that loads late applies from the next change to the typed operators. Phone search reads its preset the same way.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/queries/embedded-search.test.ts`

## Prior art

_not recorded_
