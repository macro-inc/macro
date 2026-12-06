---
pr: 4562
title: "fix(soup): apply context menu actions to full multi-selection"
date: 2026-07-07
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-entity-context-menu.tsx"
severity: user-facing
source: enriched
---

# fix(soup): apply context menu actions to full multi-selection

[#4562](https://github.com/macro-inc/macro/pull/4562), merged 2026-07-07.

## Symptom

A context menu action on a selected list row could affect only that row even when several rows were selected.

## Root cause

`SoupEntityContextMenu` always passed a one-element array to `SoupEntityActionsMenu`.

## Fix

`soup-entity-context-menu.tsx` passes the whole selection when the clicked row belongs to it. Right-clicking another row still passes just that row, and the existing action builder handles multi-selection eligibility.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
