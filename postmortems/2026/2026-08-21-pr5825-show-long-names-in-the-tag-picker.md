---
pr: 5825
title: "fix(tags): show long names in the tag picker"
date: 2026-08-21
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/TagPicker.tsx"
severity: user-facing
source: backfilled
---

# fix(tags): show long names in the tag picker

[#5825](https://github.com/macro-inc/macro/pull/5825), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

Long tag names were unreadable in the picker on a task block. A name like `features/team-permissions` showed as `features/te...`, so tags that share a prefix could not be told apart.

The menu was a fixed 16rem. Hover filter and edit actions still reserved space while invisible. The label truncated instead of using leftover space in the row.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
