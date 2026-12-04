---
pr: 2546
title: "fix(tasks): update property delete buttons to use subtle X style"
date: 2026-04-13
area: "tasks"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/propertyValue/DateValue.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/LinkValue.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/SelectValue.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/ValueComponents.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): update property delete buttons to use subtle X style

[#2546](https://github.com/macro-inc/macro/pull/2546), merged 2026-04-13.

## Symptom

Delete controls for status, priority, date, and link properties used a red background that differed from the assignee control.

## Root cause

`DateValue.tsx`, `LinkValue.tsx`, and `SelectValue.tsx` used `PropertyValueDeleteButton` for removal.

## Fix

Those components use the subtle X icon treatment for removal. `ValueComponents.tsx` drops the unused delete and edit button components.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
