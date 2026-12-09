---
pr: 6182
title: "fix(calendar): distinguish failed team OOO fetch from empty result"
date: 2026-09-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/SidePanelSections.tsx"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
severity: user-facing
source: enriched
---

# fix(calendar): distinguish failed team OOO fetch from empty result

[#6182](https://github.com/macro-inc/macro/pull/6182), merged 2026-09-03.

## Symptom

Calendar's Team out of office panel displayed the empty message when loading failed.

## Root cause

`use-team-ooo.ts` collapsed absent query data into an empty list without returning query status to the panel.

## Fix

`SidePanelSections.tsx` renders a loading skeleton, an error message, or an empty result based on the query status. `use-team-ooo.ts` reads overlay data only on success.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
