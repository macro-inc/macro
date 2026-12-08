---
pr: 3514
title: "fix(property): clicking on item in popover causes click to propagate"
date: 2026-05-26
area: "property"
crates: []
paths:
  - "js/app/packages/property/src/editors/popover/EditorPopover.tsx"
severity: user-facing
source: enriched
---

# fix(property): clicking on item in popover causes click to propagate

[#3514](https://github.com/macro-inc/macro/pull/3514), merged 2026-05-26.

## Symptom

Clicking a property editor popover item also triggered handlers outside the popover.

## Root cause

Clicks on `Dropdown.Group` in `EditorPopover.tsx` bubbled to ancestor handlers.

## Fix

`EditorPopover.tsx` stops click propagation on `Dropdown.Group`. Item clicks are handled inside the popover without bubbling past the group.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
