---
pr: 1419
title: "fix(soup): emailViews and importance"
date: 2026-02-09
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filters.ts"
severity: user-facing
source: backfilled
---

# fix(soup): emailViews and importance

[#1419](https://github.com/macro-inc/macro/pull/1419), merged 2026-02-09.

## Symptom

A regression was causing excessive pagination when fetching emails in some inboxes. The frontend was fetching emails for both `Inbox` and `Other` views simultaneously and filtering client-side, resulting in poor performance.

## Root cause

_not recorded_

## Fix

Updates `Inbox` and `Other` macro views to use the `inbox` emailView and the new `importance` parameter introduced in #1316.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
