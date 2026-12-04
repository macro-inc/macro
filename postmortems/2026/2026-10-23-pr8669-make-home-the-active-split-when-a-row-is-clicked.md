---
pr: 8669
title: "fix(home): make Home the active split when a row is clicked"
date: 2026-10-23
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeList.tsx"
severity: user-facing
source: enriched
---

# fix(home): make Home the active split when a row is clicked

[#8669](https://github.com/macro-inc/macro/pull/8669), merged 2026-10-23.

## Symptom

Clicking a Home row while another split was active could leave the keyboard and window title on that split.

## Root cause

Home canceled the mouse press to handle row actions, so the browser never focused Home and the split activation tracker had no focus change to follow.

## Fix

Activate Home in the row press handler in `HomeList.tsx` before opening the item. Focus the list after inline opening if Home is still active.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
