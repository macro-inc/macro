---
pr: 1745
title: "fix: mark done from inside blocks"
date: 2026-03-02
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/use-entity-action-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix: mark done from inside blocks

[#1745](https://github.com/macro-inc/macro/pull/1745), merged 2026-03-02.

## Symptom

The Mark Done hotkey was unavailable while working inside an entity block.

## Root cause

In `next-soup/actions/use-entity-action-hotkeys.ts`, the Mark Done registration belonged to the Soup hotkey group and its target helper always consulted Soup selection first.

## Fix

The registration leaves the group so it can run inside an open block. The target helper checks Soup selection only when the split contains the unified list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
