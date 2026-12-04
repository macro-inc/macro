---
pr: 1802
title: "fix(email): Always archive when marking as done"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/app/component/next-soup/utils.ts"
severity: user-facing
source: backfilled
---

# fix(email): Always archive when marking as done

[#1802](https://github.com/macro-inc/macro/pull/1802), merged 2026-03-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Always archive the email when marking as done - don't unarchive it if it's already done. Was resulting in weird behavior where marking as done in All view was actually marking is as Undone

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
