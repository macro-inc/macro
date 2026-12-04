---
pr: 2176
title: "fix(email): cap reply recipient list to 3 people max"
date: 2026-03-25
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(email): cap reply recipient list to 3 people max

[#2176](https://github.com/macro-inc/macro/pull/2176), merged 2026-03-25.

## Symptom

The inline email reply could show more than three recipient names when there was enough room.

## Root cause

The width-based loop in `block-email/component/BaseInput.tsx` considered the entire recipient list.

## Fix

The loop considers at most `MAX_VISIBLE_RECIPIENTS`, set to three. The existing width limit can still show fewer names, with overflow represented by the existing count.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
