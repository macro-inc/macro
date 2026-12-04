---
pr: 2873
title: "fix(tasks): no delete prop btn in composer"
date: 2026-04-24
area: "tasks"
crates: []
paths:
  - "js/app/packages/block-md/component/ComposeTask.tsx"
  - "js/app/packages/core/component/Properties/component/panel/PropertyGrid.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): no delete prop btn in composer

[#2873](https://github.com/macro-inc/macro/pull/2873), merged 2026-04-24.

## Symptom

The task composer showed delete and pin actions on draft properties.

## Root cause

The shared property grid enabled property actions without letting the composer opt out.

## Fix

Expose `withDelete` and `withPin` on `PropertyGrid.tsx`. Pass false for both from `js/app/packages/block-md/component/ComposeTask.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
