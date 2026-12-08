---
pr: 3917
title: "fix(soup-view): save group-by as history entry state"
date: 2026-06-09
area: "soup-view"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup-view): save group-by as history entry state

[#3917](https://github.com/macro-inc/macro/pull/3917), merged 2026-06-09.

## Symptom

Using Back or Forward in a split could restore the wrong Soup grouping, including after explicitly choosing no grouping.

## Root cause

`SoupViewList` stored grouping as a local preference keyed to the view, so multiple entries shared the setting.

## Fix

`soup-view.tsx` captures grouping in each split history entry and records explicit no grouping as null. Fresh entries use the view default.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1415](https://github.com/macro-inc/macro/pull/1415): introduced Soup state restoration across navigation.
