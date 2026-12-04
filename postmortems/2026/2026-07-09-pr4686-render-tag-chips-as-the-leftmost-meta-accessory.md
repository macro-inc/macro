---
pr: 4686
title: "fix(tags): render tag chips as the leftmost meta accessory for all entity rows"
date: 2026-07-09
area: "tags"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/wide-layout.tsx"
severity: user-facing
source: backfilled
---

# fix(tags): render tag chips as the leftmost meta accessory for all entity rows

[#4686](https://github.com/macro-inc/macro/pull/4686), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #4648: move the document/email/chat tag blocks to the top of the row meta slot so tag chips are the leftmost accessory for every entity type. Previously task rows rendered their status/priority/assignee editors before the tags (visible in search), so tags were not left-aligned like other rows.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
