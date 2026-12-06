---
pr: 814
title: "fix(soup): unread indicator wasn't showing"
date: 2026-01-07
area: "soup"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix(soup): unread indicator wasn't showing

[#814](https://github.com/macro-inc/macro/pull/814), merged 2026-01-07.

## Symptom

The unread indicator could be hidden on entity rows.

## Root cause

`EntityWithEverything.tsx` placed the unread indicator in a container with negative stacking order.

## Fix

Removed the negative stacking order and made the indicator hide on button hover or when the row is highlighted. The checkbox also stops click and mouse-down propagation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
