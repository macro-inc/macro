---
pr: 3951
title: "fix(cmd+k): menu scroll on hover"
date: 2026-06-10
area: "cmd+k"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandItem.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: enriched
---

# fix(cmd+k): menu scroll on hover

[#3951](https://github.com/macro-inc/macro/pull/3951), merged 2026-06-10.

## Symptom

Hovering over an item could scroll the command menu as selection changed.

## Root cause

The command menu tied scroll-to-selected behavior to selection changes without distinguishing hover from keyboard navigation.

## Fix

Track whether to scroll in `js/app/packages/app/component/command/CommandMenu.tsx`. Pass that state into the list so keyboard navigation can request scrolling and hover can suppress it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
