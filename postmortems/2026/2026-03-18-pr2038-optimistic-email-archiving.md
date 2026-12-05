---
pr: 2038
title: "fix(soup): optimistic email archiving"
date: 2026-03-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
severity: user-facing
source: enriched
---

# fix(soup): optimistic email archiving

[#2038](https://github.com/macro-inc/macro/pull/2038), merged 2026-03-18.

## Symptom

_not recorded_

## Root cause

`makeMarkDoneAction` started `archiveEmail` without waiting for its promise.

## Fix

`make-mark-done-action.ts` awaits `archiveEmail`. The mark-done action now waits for the archive operation before proceeding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1802](https://github.com/macro-inc/macro/pull/1802): Established that marking an email done should archive it.
