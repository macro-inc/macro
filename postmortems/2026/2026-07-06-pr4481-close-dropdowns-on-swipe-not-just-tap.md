---
pr: 4481
title: "fix(ui): close dropdowns on swipe, not just tap"
date: 2026-07-06
area: "ui"
crates: []
paths:
  - "js/app/packages/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(ui): close dropdowns on swipe, not just tap

[#4481](https://github.com/macro-inc/macro/pull/4481), merged 2026-07-06.

## Symptom

On mobile, a swipe outside an open dropdown left it floating over content that had scrolled away.

## Root cause

The dismissable-layer primitive waited for an outside click, which a swipe does not generate.

## Fix

In `ui/components/Dropdown.tsx`, touch handlers detect swipes starting outside the menu. Movement past the threshold dispatches Escape through the existing top-layer dismissal path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
