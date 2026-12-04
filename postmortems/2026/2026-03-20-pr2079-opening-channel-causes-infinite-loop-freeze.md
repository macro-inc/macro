---
pr: 2079
title: "fix(channel): opening channel causes infinite loop freeze"
date: 2026-03-20
area: "channel"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/posthog.tsx"
severity: user-facing
source: enriched
---

# fix(channel): opening channel causes infinite loop freeze

[#2079](https://github.com/macro-inc/macro/pull/2079), merged 2026-03-20.

## Symptom

Opening a channel could put the app into an infinite loop and freeze it.

## Root cause

In `app/lib/analytics/posthog.tsx`, `ShowFeatureFlag` resolved its children through Solid's `children` helper before the flag-controlled `Show`. The precise interaction with the block system is unrecorded.

## Fix

Render JSX children directly inside a keyed `Show`. Remove the child resolver and render-function form from `ShowFeatureFlag`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
