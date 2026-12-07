---
pr: 8000
title: "fix(calls): add padding to New call dropdown menu"
date: 2026-10-13
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/NewMeetingButton.tsx"
severity: user-facing
source: enriched
---

# fix(calls): add padding to New call dropdown menu

[#8000](https://github.com/macro-inc/macro/pull/8000), merged 2026-10-13.

## Symptom

Items in the Calls page's New call dropdown sat flush against its edges.

## Root cause

In `NewMeetingMenu`, the dropdown items were direct children of `Dropdown.Content` and missed the group's padding.

## Fix

Wrap the items in `Dropdown.Group` in `NewMeetingButton.tsx`. The wrapper supplies the shared menu padding and background.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
