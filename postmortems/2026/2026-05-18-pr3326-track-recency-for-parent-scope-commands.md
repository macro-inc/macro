---
pr: 3326
title: "fix(command): track recency for parent-scope commands"
date: 2026-05-18
area: "command"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: enriched
---

# fix(command): track recency for parent-scope commands

[#3326](https://github.com/macro-inc/macro/pull/3326), merged 2026-05-18.

## Symptom

Commands that open a nested scope, such as Change theme, did not appear in command menu recency.

## Root cause

`CommandMenuInner` returned after activating a nested scope before reaching `trackCommandUsage`.

## Fix

Move `trackCommandUsage(item.id)` earlier in `CommandMenu.tsx`. Activating a parent-scope command now records it before entering its nested list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
