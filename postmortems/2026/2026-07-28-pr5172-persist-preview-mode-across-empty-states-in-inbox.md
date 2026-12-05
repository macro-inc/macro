---
pr: 5172
title: "fix: persist preview mode across empty states in inbox"
date: 2026-07-28
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-preview-availability.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-preview-availability.ts"
severity: user-facing
source: enriched
---

# fix: persist preview mode across empty states in inbox

[#5172](https://github.com/macro-inc/macro/pull/5172), merged 2026-07-28.

## Symptom

An empty Inbox result could turn off preview mode permanently or consume the first-load preview default.

## Root cause

`useSoupPreviewAvailability` treated an empty result as an exit, and the default engage path did not wait for a previewable row.

## Fix

Remember when the hook suspended preview. Restore it and reopen the focused item when rows return and the layout allows it. Keep the initial preview default pending until there is an entity.

## How it was found

_not recorded_

## Prevention

Added suspension, explicit exit, and restoration cases in `use-soup-preview-availability.test.ts`.

## Prior art

- [#5171](https://github.com/macro-inc/macro/pull/5171): Prevented Soup preview from closing during a tab's pending fetch.
