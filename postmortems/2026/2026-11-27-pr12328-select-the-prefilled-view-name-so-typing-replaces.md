---
pr: 12328
title: "fix(saved-views): select the prefilled view name so typing replaces it"
date: 2026-11-27
area: "saved-views"
crates:
  - "web"
paths:
  - "apps/web/src/features/saved-views/components/saved-view-dialog.test.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-dialog.tsx"
severity: user-facing
source: enriched
---

# fix(saved-views): select the prefilled view name so typing replaces it

[#12328](https://github.com/macro-inc/macro/pull/12328), merged 2026-11-27.

## Symptom

Typing into the Save view dialog appended to the default name.

## Root cause

The saved-view form focused its prefilled input without selecting the text.

## Fix

Select the field's contents on focus in `apps/web/src/features/saved-views/components/saved-view-dialog.tsx`. Typing can replace the default name immediately.

## How it was found

A desktop run and a new unit test reproduced the appended name.

## Prevention

Cover replacement typing in `apps/web/src/features/saved-views/components/saved-view-dialog.test.tsx`.

## Prior art

None found.
