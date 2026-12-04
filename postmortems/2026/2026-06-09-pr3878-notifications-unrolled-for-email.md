---
pr: 3878
title: "fix(soup): notifications unrolled for email"
date: 2026-06-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): notifications unrolled for email

[#3878](https://github.com/macro-inc/macro/pull/3878), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This is was caused by the mapping fix in #3792 for `toNotificationEntity` that correctly mapped the emails to their corresponding notification type. This was originally not mapped before this PR either by mistake or intentionally.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
