---
pr: 1774
title: "fix(list): move list selection on mark done if selection containes emails - regadless of view"
date: 2026-03-04
area: "list"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
severity: user-facing
source: enriched
---

# fix(list): move list selection on mark done if selection containes emails - regadless of view

[#1774](https://github.com/macro-inc/macro/pull/1774), merged 2026-03-04.

## Symptom

The list selection could remain on an email after marking it done removed it from the view.

## Root cause

`makeMarkDoneAction` advanced to `nextEntity` only when `shouldNavigate` was true, even though marking email done removes it from every view.

## Fix

`make-mark-done-action.ts` checks whether any affected entity is email. It advances to `nextEntity` when an email will disappear even if `shouldNavigate` is false.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
