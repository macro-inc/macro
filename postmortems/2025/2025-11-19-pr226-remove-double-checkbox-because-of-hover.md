---
pr: 226
title: "fix(soup): remove double checkbox because of hover"
date: 2025-11-19
area: "soup"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix(soup): remove double checkbox because of hover

[#226](https://github.com/macro-inc/macro/pull/226), merged 2025-11-19.

## Symptom

Hovering a unified-list entity could show two checkbox outlines.

## Root cause

`EntityWithEverything` applied the checkbox ring and unchecked background when either
the row was selected or its local hover signal was true.

## Fix

`js/app/packages/macro-entity/src/components/EntityWithEverything.tsx` removes the row
hover signal and its handlers. The checkbox ring and unchecked panel background now
depend on selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
