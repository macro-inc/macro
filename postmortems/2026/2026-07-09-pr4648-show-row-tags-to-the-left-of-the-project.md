---
pr: 4648
title: "fix(tags): show row tags to the left of the project breadcrumb"
date: 2026-07-09
area: "tags"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/wide-layout.tsx"
severity: user-facing
source: backfilled
---

# fix(tags): show row tags to the left of the project breadcrumb

[#4648](https://github.com/macro-inc/macro/pull/4648), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #4611: the tags-left-of-breadcrumb placement was only applied to project rows. Move ProjectBreadCrumb to the end of the row meta slot so document/email/chat tags render to its left too (e.g. files inside a folder).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
