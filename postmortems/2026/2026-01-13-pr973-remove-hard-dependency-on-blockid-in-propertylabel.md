---
pr: 973
title: "fix(tasks): remove hard dependency on blockId in PropertyLabel"
date: 2026-01-13
area: "tasks"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/panel/PropertyLabel.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): remove hard dependency on blockId in PropertyLabel

[#973](https://github.com/macro-inc/macro/pull/973), merged 2026-01-13.

## Symptom

`PropertyLabel` required a block context even when rendered in the create-task menu.

## Root cause

`PropertyLabel.tsx` called `useBlockId` unconditionally, although only one action used the ID.

## Fix

Switched to `useMaybeBlockId`. The action that needs a block ID now exits early when the component is rendered outside a block.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
