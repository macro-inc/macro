---
pr: 5050
title: "fix(automations): disable duplicate action for automation entities"
date: 2026-07-21
area: "automations"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-copy-action.ts"
severity: user-facing
source: enriched
---

# fix(automations): disable duplicate action for automation entities

[#5050](https://github.com/macro-inc/macro/pull/5050), merged 2026-07-21.

## Symptom

Using Duplicate on an automation returned “Unsupported entity type provided.”

## Root cause

The frontend's shared `makeCopyAction` predicate accepted automation entities even though backend copy did not support them.

## Fix

Exclude automations from `canExecute` in `features/next-soup/actions/make-copy-action.ts`. The shared gate covers the context menu, hotkey, and command palette.

## How it was found

A user reported the error from the Duplicate action.

## Prevention

No new regression test added.

## Prior art

None found.
