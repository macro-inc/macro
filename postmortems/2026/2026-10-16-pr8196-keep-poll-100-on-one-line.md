---
pr: 8196
title: "fix(forms): keep poll 100% on one line"
date: 2026-10-16
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-form/components/poll/poll-bars.test.tsx"
  - "apps/web/src/features/block-form/components/poll/poll-bars.tsx"
severity: user-facing
source: backfilled
---

# fix(forms): keep poll 100% on one line

[#8196](https://github.com/macro-inc/macro/pull/8196), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

A poll with a unanimous option rendered `100%` on two lines (`100` then `%`). The report screenshot from the channel poll about Shift+Enter splits shows that wrap.

Inter 12px medium tabular `100%` is ~35px. The percent column was `w-8` (32px), and some engines break before `%`.

## Fix

The percent column is `w-10` (40px) with `whitespace-nowrap`, so `0%`–`100%` stay a single right-aligned run. Option labels still truncate.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-form/components/poll/poll-bars.test.tsx`

## Prior art

_not recorded_
