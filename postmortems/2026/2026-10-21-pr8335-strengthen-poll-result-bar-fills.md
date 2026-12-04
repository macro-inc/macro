---
pr: 8335
title: "fix(forms): strengthen poll result bar fills"
date: 2026-10-21
area: "forms"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-form/components/poll/poll-bars.tsx"
severity: user-facing
source: backfilled
---

# fix(forms): strengthen poll result bar fills

[#8335](https://github.com/macro-inc/macro/pull/8335), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

The viewer's own vote used `bg-accent-bg` for both the option button and the filled portion of the bar (8% accent), so the result fill disappeared. Other options used `bg-active` (6% ink), which barely read against the track. Wrapping of `100%` already landed in #8196; this is the remaining fill change from #7968.

## Fix

The overlay fill is stronger than the button background: 20% accent on the voted option, 10% ink on the others.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
