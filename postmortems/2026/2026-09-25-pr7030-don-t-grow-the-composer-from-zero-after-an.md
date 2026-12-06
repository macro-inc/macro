---
pr: 7030
title: "fix(agents): don't grow the composer from zero after an offscreen mount"
date: 2026-09-25
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
severity: user-facing
source: enriched
---

# fix(agents): don't grow the composer from zero after an offscreen mount

[#7030](https://github.com/macro-inc/macro/pull/7030), merged 2026-09-25.

## Symptom

After a cold Home load, the composer could animate up from zero height.

## Root cause

`ChatComposer` pinned its height using a `ResizeObserver` reading taken while the content was detached by Suspense.

## Fix

`ChatComposer.tsx` ignores measurements from detached content. The first attached measurement pins the natural height, and later height changes still animate.

## How it was found

Observer logs showed a zero measurement while detached followed by a nonzero attached measurement.

## Prevention

`ChatComposer.test.tsx` verifies that an offscreen mount does not animate from zero.

## Prior art

None found.
