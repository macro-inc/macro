---
pr: 7942
title: "fix(resize): update gutter divider color token"
date: 2026-10-12
area: "resize"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/Resize/Resize.tsx"
severity: user-facing
source: enriched
---

# fix(resize): update gutter divider color token

[#7942](https://github.com/macro-inc/macro/pull/7942), merged 2026-10-12.

## Symptom

The resize gutter divider used a muted edge color instead of the frame boundary color.

## Root cause

`Gutter` assigned the `border-edge-muted` token.

## Fix

`apps/web/src/lib/core/component/Resize/Resize.tsx` uses `border-edge-frame` on the
gutter. It now uses the design token for a frame boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
