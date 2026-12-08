---
pr: 3779
title: "fix(soup): can't mark done in inbox noise tab"
date: 2026-06-04
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
severity: user-facing
source: enriched
---

# fix(soup): can't mark done in inbox noise tab

[#3779](https://github.com/macro-inc/macro/pull/3779), merged 2026-06-04.

## Symptom

Mark Done was unavailable in the Inbox Noise tab.

## Root cause

The allowed views in `make-mark-done-action.ts` omitted `inbox-noise`.

## Fix

`make-mark-done-action.ts` adds `inbox-noise` to the applicable views. The existing action can now run there.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
