---
pr: 2242
title: "fix(search): local fuzzy document search returns non-document results"
date: 2026-03-27
area: "search"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/next-soup/filters/configs.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(search): local fuzzy document search returns non-document results

[#2242](https://github.com/macro-inc/macro/pull/2242), merged 2026-03-27.

## Symptom

Local fuzzy search in Documents & Files could return non-document entities.

## Root cause

The view presets used `not-task`, which removes tasks but permits other non-document types. Restoring persisted state could also bypass the active tab's current preset.

## Fix

Add `document-or-file` in `filters/configs.ts` and use it in the Documents & Files presets. Apply the active preset when restoring the soup view, using persisted filters as a fallback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
