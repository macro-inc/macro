---
pr: 2675
title: "fix(soup): bulk marking emails as done happens in parallel"
date: 2026-04-20
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
severity: user-facing
source: enriched
---

# fix(soup): bulk marking emails as done happens in parallel

[#2675](https://github.com/macro-inc/macro/pull/2675), merged 2026-04-20.

## Symptom

Bulk marking emails done processed the archive requests one at a time.

## Root cause

`makeMarkDoneAction` awaited each `archiveEmail` call inside a loop.

## Fix

`make-mark-done-action.ts` maps the whole selection and awaits it with `Promise.all`. Email archives can run in parallel with optimistic exclusion enabled.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1802](https://github.com/macro-inc/macro/pull/1802): Made email archiving part of mark done.
- [#2038](https://github.com/macro-inc/macro/pull/2038): Added optimistic email archiving in the list.
