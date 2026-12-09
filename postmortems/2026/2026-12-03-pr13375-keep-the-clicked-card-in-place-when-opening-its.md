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
source: enriched
---

# fix(splits): keep the clicked card in place when opening its session beside it

[#13375](https://github.com/macro-inc/macro/pull/13375), merged 2026-12-03.

## Symptom

Clicking the text of Open Session on an agent card opened a neighboring split and could scroll the channel hundreds of pixels away from the card.

## Root cause

`captureElementScrollAnchor` tracked the label under the pointer. The narrower channel hid that label via a container query, and its zero-size rectangle was mistaken for movement while the resize hold was active.

## Fix

`scrollAnchor.ts` measures the clicked element while it still has a box. When the box vanishes, it follows the nearest captured ancestor that still has one and preserves the recorded offset.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/scrollAnchor.test.ts` updates the lost-box and ancestor-anchor regression coverage.

## Prior art

- [#6950](https://github.com/macro-inc/macro/pull/6950): Introduced holding the clicked element in view while a neighboring split opens.
