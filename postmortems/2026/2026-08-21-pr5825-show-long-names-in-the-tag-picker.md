---
pr: 5825
title: "fix(tags): show long names in the tag picker"
date: 2026-08-21
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/TagPicker.tsx"
severity: user-facing
source: enriched
---

# fix(tags): show long names in the tag picker

[#5825](https://github.com/macro-inc/macro/pull/5825), merged 2026-08-21.

## Symptom

Long tag names in the task picker were truncated so similar prefixes were hard to distinguish.

## Root cause

In `TagPicker.tsx`, the popover was 16 rem wide and the row's label did not grow into free space.

## Fix

Increase the picker width to 24 rem subject to the viewport cap. Give the label `flex-1` in `apps/web/src/features/property/tags/TagPicker.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
