---
pr: 4029
title: "fix(soup): active tab not restored"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): active tab not restored

[#4029](https://github.com/macro-inc/macro/pull/4029), merged 2026-06-12.

## Symptom

Soup could lose the active tab when restoring a saved view.

## Root cause

_not recorded_

## Fix

Read the persisted tab, grouping, and collapsed groups in `SoupView`. Restore that state in the same batch as `soupView.initialize` in `soup-view.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1415](https://github.com/macro-inc/macro/pull/1415): It added state restoration in the same view.
