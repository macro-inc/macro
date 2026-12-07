---
pr: 2082
title: "fix(core): fix split header crash"
date: 2026-03-20
area: "core"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: enriched
---

# fix(core): fix split header crash

[#2082](https://github.com/macro-inc/macro/pull/2082), merged 2026-03-20.

## Symptom

The split header could crash.

## Root cause

_not recorded_

## Fix

In `split-layout/components/SplitHeader.tsx`, the navigation controls now keep their flex wrapper mounted. The conditional `Show` is inside that wrapper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
