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
source: backfilled
---

# fix(tasks): update property delete buttons to use subtle X style

[#2546](https://github.com/macro-inc/macro/pull/2546), merged 2026-04-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Replace the red background delete buttons on property values (status, priority, date, links) with the subtle X icon style matching the assignee property
- Remove unused `PropertyValueDeleteButton` and `PropertyValueEditButton` components

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
