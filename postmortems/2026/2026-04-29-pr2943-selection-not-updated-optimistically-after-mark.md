---
pr: 2943
title: "fix(soup): selection not updated optimistically after mark as done"
date: 2026-04-29
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
severity: user-facing
source: enriched
---

# fix(soup): selection not updated optimistically after mark as done

[#2943](https://github.com/macro-inc/macro/pull/2943), merged 2026-04-29.

## Symptom

Soup selection changed only after the mark-done operation completed.

## Root cause

`makeMarkDoneAction` awaited `execute` before updating selection.

## Fix

`make-mark-done-action.ts` moves the await after the selection update. The visible selection can advance while the mutation is pending.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1774](https://github.com/macro-inc/macro/pull/1774): Updated how mark-done chooses the next selected row.
- [#2038](https://github.com/macro-inc/macro/pull/2038): Added an await for email archiving in the same mark-done action.
