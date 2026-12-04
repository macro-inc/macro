---
pr: 634
title: "fix(CimmandK): fixed corner clipping"
date: 2025-12-15
area: "cimmandk"
crates: []
paths:
  - "js/app/packages/app/component/command/Konsole.tsx"
severity: user-facing
source: enriched
---

# fix(CimmandK): fixed corner clipping

[#634](https://github.com/macro-inc/macro/pull/634), merged 2025-12-15.

## Symptom

The command menu had a clipped corner.

## Root cause

`KommandMenu` in `Konsole.tsx` applied `bg-dialog` to its inner overflow container.

## Fix

Removed `bg-dialog` from the inner container in `Konsole.tsx`. The container retains its size and overflow rules.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#589](https://github.com/macro-inc/macro/pull/589): Updated command menu dialog styling in the same component.
