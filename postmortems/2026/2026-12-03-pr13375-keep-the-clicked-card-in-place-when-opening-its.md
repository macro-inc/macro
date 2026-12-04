---
pr: 13375
title: "fix(splits): keep the clicked card in place when opening its session beside it"
date: 2026-12-03
area: "splits"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/README.md"
  - "apps/web/src/lib/core/util/scrollAnchor.test.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.ts"
severity: user-facing
source: backfilled
---

# fix(splits): keep the clicked card in place when opening its session beside it

[#13375](https://github.com/macro-inc/macro/pull/13375), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The element anchor still measures the clicked element while it has a box, at any position, including the scroller's top edge. Only when the element has lost its box (a zero-size rect) does it follow the nearest ancestor that still has one, at the offset between them recorded when the click was captured. For the card that is the button itself, so the button stays where it was clicked. Every other case measures exactly as before; the case that changes always produced a wrong scroll write before.

Where a session opens is unchanged and already matches the mention links in a message: a new split on desktop, the existing split focused when the session is already open, in place on phones.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/scrollAnchor.test.ts`

## Prior art

_not recorded_
