---
pr: 1597
title: "fix(soup): part of list goes blank when editing task properties"
date: 2026-02-19
area: "soup"
crates: []
paths:
  - "js/app/packages/entity/src/extractors-property/entity-key-properties.tsx"
severity: user-facing
source: enriched
---

# fix(soup): part of list goes blank when editing task properties

[#1597](https://github.com/macro-inc/macro/pull/1597), merged 2026-02-19.

## Symptom

Part of the list went blank when editing a task.

## Root cause

In `entity-key-properties.tsx`, `Modals` had no local Suspense boundary.

## Fix

Wrap `Modals` in `Suspense` inside `EntityKeyProperties`. A pending modal can suspend without clearing the surrounding list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
